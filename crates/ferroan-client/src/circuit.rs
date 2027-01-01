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
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPServer.cs
//     (PacketReceived, HandleUseCircuitCode, SendAckImmediate, SendAcks,
//      CompletePing, SendPing, HandleUnacked, OutgoingPacketHandler,
//      SendPacketFinal, LogoutHandler, DeactivateClientDueToTimeout, AddClient)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPClient.cs
//     (constructor, UpdateRoundTrip, TickLastPacketReceived,
//      throttle setup, SetThrottles, resend and category send gate)
//   Source/OpenSim.Region.ClientStack.LindenUDP/TokenBucket.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/ThrottleRates.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (SendLogoutPacket, Close, CloseWithoutChecks, Kick,
//      SendShutdownConnectionNotice, HandleCompleteAgentMovement,
//      HandleAgentPause, HandleAgentResume, SendChatMessage,
//      SendAgentAlertMessage, HandleTeleportLocationRequest,
//      SendTeleportStart, SendLocalTeleport, SendTeleportFailed, SendMapBlock,
//      SendAgentDataUpdate)
//   Addons/OpenSim.Addons.Groups/GroupsModule.cs
//     (Initialise, OnAgentDataUpdateRequest, SendAgentGroupDataUpdate,
//      SendDataUpdate)
//   Source/OpenSim.Region.ClientStack.LindenUDP/UnackedPacketCollection.cs
//     (Oldest, GetExpiredPackets)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//     (Close, CloseAgent, NewUserConnection)
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//     (MakeRootAgent, CompleteMovement)
//   Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/Presence/PresenceDetector.cs
//     (OnMakeRootAgent, DoOnMakeRootAgent)
//   Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/GridUser/ActivityDetector.cs
//     (OnMakeRootAgent, DoOnMakeRootAgent)
//   Source/OpenSim.Region.Framework/Scenes/Scene.LoginArrivals.cs
//   KanikaBreed/OpenSim-Tranquillity @ 40432e0f83d3802434f898a4e28687bd977d5cf5
// Throttle setup, SetThrottles, the resend and category send gate,
// TokenBucket.cs, ThrottleRates.cs and the scene bucket in LLUDPServer.cs
// were read at c401bceecd1684832ae8ba86a31b5ee01a4ded7b.
// Chat registration follows HandleUseCircuitCode in LLUDPServer.cs and
// Source/OpenSim.Region.CoreModules/Avatar/Chat/ChatModule.cs at the same Pin8 revision.
// Local teleport admission and Task ordering were checked against
// ScenePresence.CompleteMovement, EntityTransferModule.Teleport and
// LLClientView.SendLocalTeleport at that Pin8 revision.
// Socket-error behavior compared with OpenSimUDPBase.cs (no code copied).
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Initial UseCircuitCode ACKs bypass the ordinary sequence counter.
//! Established ACKs are queued. Reliable packets remain until acknowledgment or
//! inactivity, with the pinned server's ping-derived RTO and timer intervals.

use crate::arrival::{land_at_complete, land_at_initial, string_to_bytes};
use crate::caps::CapsRegistry;
use crate::chat::{ChatSeat, REGION_CHAT_TYPE, RegionChat, ViewerBound};
use crate::cross_attachment::CrossAttachment;
use crate::datagram_log::DatagramLog;
use crate::entity_feed::{
    AvatarPacket, EntityFeed, QUEUE_EMPTY_BELOW, QUEUE_EMPTY_INTERVAL, QUEUE_EMPTY_MS, agent_alert,
    alert_message, kill_packets, terse_packets,
};
use crate::names::{CircuitNames, RegionNames, Requested, UserName};
use crate::server_teleport::{
    HomeFailedRead, HomeOutcome, HomeSource, LandmarkAssetOutcome, LandmarkAssetSource,
    LandmarkRegionOutcome, LandmarkRegionSource, RegionHandleOutcome, RegionHandleSource,
    ServerTeleportCommand, ServerTeleportHub, ServerTeleportSeat, TeleportLandmarkDestination,
    TeleportNameDestination, TeleportNameOutcome, TeleportNameSource,
};
use crate::source_hop::{HopCommand, HopOut, HopPose, HopRequest, SourceHop};
use crate::teleport::{self, FAIL_INCOMPLETE, FAIL_PROCESS, GODLIKE, IS_FLYING, VIA_LOCATION};
use crate::throttle::{
    ASSET, CircuitThrottle, LAND, RESEND, SceneThrottle, TASK, ThrottleClock, ThrottleShare, WIND,
};
use crate::viewer_bakes::{
    MAX_PENDING_WEARABLES, WEARABLES_DELAY, WornLayer, cached_texture_response, wearables_update,
};
use crate::world_map::{
    CircuitWorldMap, MapBlockRequestData, MapSearchAlert, NO_MATCHES_ALERT, Replies,
    SHORT_NAME_ALERT, WorldMap,
};
use crate::{ArrivalConfig, HandshakeConfig};
use ferroan_diag::{
    self, Kind, REGION_INBOUND_RETRY, REGION_MOVEMENT_LISTENER, UDP_AVATAR_HOLD, UDP_CIRCUIT_INBOX,
    UDP_COUNT_BYTE, UDP_DATAGRAM, UDP_GROUP_MEMBER_HOLD, UDP_LAND_ADMISSION, UDP_LAND_REPLY_HOLD,
    UDP_MAP_HOLD, UDP_PENDING_LOGIN_BURST, UDP_PENDING_LOGINS, UDP_SPLIT_DATAGRAMS,
    UDP_SPLIT_PREFIX, UDP_SPLIT_SECTION, UDP_TASK_OUTBOX, UDP_UNACKED, UDP_WEARABLES_PENDING,
};
use ferroan_protocol::msgs::{
    AbortXfer, AcceptFriendship, ActivateGestures, ActivateGroup, AgentAnimation,
    AgentCachedTexture, AgentDataUpdate, AgentDataUpdateRequest, AgentGroupDataUpdate,
    AgentIsNowWearing, AgentPause, AgentRequestSit, AgentResume, AgentSetAppearance, AgentSit,
    AgentThrottle, AgentUpdate, AgentWearablesRequest, AvatarInterestsReply, AvatarNotesUpdate,
    AvatarPickerReply, AvatarPickerRequest, AvatarPropertiesReply, AvatarPropertiesRequest,
    AvatarPropertiesUpdate, ChatFromViewer, ClassifiedDelete, ClassifiedInfoRequest,
    CompleteAgentMovement, CompletePingCheck, ConfirmXferPacket, CopyInventoryItem,
    CreateGroupReply, CreateGroupRequest, CreateInventoryFolder, CreateInventoryItem, DeRezObject,
    DeactivateGestures, DeclineFriendship, DetachAttachmentIntoInv, DisableSimulator,
    EconomyDataRequest, EjectUser, EstateCovenantRequest, EstateOwnerMessage, ForceObjectSelect,
    ForceScriptControlRelease, FreezeUser, GenericMessage, GetScriptRunning,
    GroupAccountDetailsRequest, GroupAccountSummaryRequest, GroupAccountTransactionsRequest,
    GroupActiveProposalsRequest, GroupMembersReply, GroupMembersRequest, GroupNoticeRequest,
    GroupNoticesListReply, GroupNoticesListRequest, GroupProfileReply, GroupProfileRequest,
    GroupTitlesReply, GroupTitlesRequest, GroupVoteHistoryRequest, ImprovedInstantMessage,
    KickUser, LayerData, LinkInventoryItem, LogoutReply, LogoutRequest, MapBlockReply,
    MapBlockRequest, MapNameRequest, ModifyLand, MoneyBalanceRequest, MoveInventoryFolder,
    MoveInventoryItem, MoveTaskInventory, MultipleObjectUpdate, ObjectAdd, ObjectAttach, ObjectBuy,
    ObjectClickAction, ObjectDeGrab, ObjectDelink, ObjectDescription, ObjectDeselect, ObjectDetach,
    ObjectDrop, ObjectDuplicate, ObjectExtraParams, ObjectFlagUpdate, ObjectGrab, ObjectGrabUpdate,
    ObjectImage, ObjectLink, ObjectMaterial, ObjectName, ObjectOwner, ObjectPermissions,
    ObjectSaleInfo, ObjectSelect, ObjectShape, ObjectSpinStart, ObjectSpinStop, ObjectSpinUpdate,
    OfflineNotification, OnlineNotification, PacketAck, ParcelAccessListRequest,
    ParcelAccessListUpdate, ParcelBuy, ParcelBuyPass, ParcelDeedToGroup, ParcelDivide,
    ParcelDwellRequest, ParcelGodForceOwner, ParcelGodMarkAsContent, ParcelInfoRequest, ParcelJoin,
    ParcelObjectOwnersRequest, ParcelOverlay, ParcelPropertiesRequest, ParcelPropertiesUpdate,
    ParcelReclaim, ParcelRelease, ParcelReturnObjects, ParcelSelectObjects,
    ParcelSetOtherCleanTime, PickDelete, PurgeInventoryDescendents, RegionHandleRequest,
    RegionHandshakeReply, RemoveInventoryFolder, RemoveInventoryItem, RemoveInventoryObjects,
    RemoveTaskInventory, RequestGodlikePowers, RequestMultipleObjects,
    RequestObjectPropertiesFamily, RequestPayPrice, RequestRegionInfo, RequestTaskInventory,
    RequestXfer, RezMultipleAttachmentsFromInv, RezObject, RezScript, RezSingleAttachmentFromInv,
    ScriptAnswerYes, ScriptDialogReply, ScriptReset, SendXferPacket, SetAlwaysRun,
    SetGroupAcceptNotices, SetScriptRunning, SetStartLocationRequest, SoundTrigger, StartPingCheck,
    TeleportLandmarkRequest, TeleportLocal, TeleportLocationRequest, TeleportLureRequest,
    TransferAbort, TransferRequest, UUIDGroupNameReply, UUIDGroupNameRequest, UUIDNameRequest,
    UpdateGroupInfo, UpdateInventoryFolder, UpdateInventoryItem, UpdateUserInfo, UseCircuitCode,
    UserInfoReply, UserInfoRequest, ViewerEffect, agent_group_data_update, avatar_interests_reply,
    avatar_properties_reply, force_object_select, group_members_reply, group_notices_list_reply,
    group_profile_reply, group_titles_reply, logout_reply, offline_notification,
    online_notification, packet_ack, start_ping_check, uuid_group_name_reply,
};
use ferroan_protocol::packet::{self, MAX_DATAGRAM};
use ferroan_protocol::reliability::{
    MAX_UNACKED, RecentSequences, ReliableWindow, SequenceCounter,
};
use ferroan_protocol::{IncomingPacket, Msg, field_str, field_to_string, split};
use ferroan_scene::outfit_window::OutfitWindow;
use ferroan_services::avatar::WearableLayers;
use std::collections::{HashMap, HashSet, VecDeque};
use std::future::Future;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::UdpSocket;
use tokio::sync::{Notify, OwnedSemaphorePermit, Semaphore, mpsc, oneshot, watch};
use tokio::time::Instant;
use uuid::Uuid;

// Q885's viewer profile row (P5.47d): the (169) `AvatarPropertiesRequest` a
// viewer posts for a bot, the bridge that takes it off this loop, and the (171)
// and (172) the frame's answer becomes. New methods of this row land there and
// not in this file, by the rule the comment below gives for Q758's; the
// declarations, the packet arm in the decode chain and the serve loop's select
// arm are the whole of this file's edit.
// Q920's people-search row (P6.46): the (26) `AvatarPickerRequest` a viewer
// posts for the grid's people finder, the job it puts on this circuit's one
// async engine, and the (28) `AvatarPickerReply` the region's answer becomes.
// Same rule as the two above: new methods of this row land there and not in this
// file, and the declaration, the packet arm in the decode chain and the serve
// loop's select arm are the whole of this file's edit.
#[path = "circuit_avatar_picker.rs"]
mod circuit_avatar_picker;
#[path = "circuit_avatar_properties.rs"]
mod circuit_avatar_properties;

/// The three builders a waiting viewer's pair goes through, exported because the
/// region builds the same two for a client on another circuit and the same event
/// for it (`UserProfileModule.cs` 200-215). Q921.
pub use circuit_avatar_properties::{
    avatar_groups_reply_event, avatar_interests_packet, avatar_properties_packet,
};

// Q916's two viewer-opened grid reads: the (65) `TeleportLandmarkRequest`, whose
// home form is the seat's own `ServerTeleport::Home` and whose landmark form
// reads the asset before the destination, and the (309) `RegionHandleRequest`,
// whose reply the seat carries back. New methods of either door land there and
// not in this file, by the rule the comment above gives for Q885's; the
// declarations, the two packet arms in the decode chain and the two serve-loop
// drain arms are the whole of this file's edit.
#[path = "circuit_landmarks.rs"]
mod circuit_landmarks;

// Q914's friendship doors: the offer a viewer raises as an instant message and
// the accept and the decline that answer it, three packets the pin registers
// async on the same engine Q862's row published a cap for. The same rule as the
// three below: the declarations, the packet arms in the decode chain and the
// serve loop's select arm are the whole of this file's edit.
#[path = "circuit_friends.rs"]
mod circuit_friends;

// Q758's groups bridge (row P5.24a): the four group requests a viewer posts,
// the spawns that take them off this loop and the packets their answers become.
// New methods of this row land there and not in this file, which is busy; the
// declarations, the packet arms in the decode chain and the serve loop's select
// arm are the whole of its edit here, as Q483's and Q490's rows did in the
// frame.
#[path = "circuit_groups.rs"]
mod circuit_groups;

// Q862's presence door (row P5.109): the `GenericMessage` (261) methods a
// viewer posts, the method table the pin keeps per client, and the (322) and
// (323) notifications their answers become. The same rule as Q758's: the
// declarations, the packet arm in the decode chain and the serve loop's select
// arm are the whole of this file's edit.
#[path = "circuit_presence.rs"]
mod circuit_presence;

// Q860's profiles bridge (row P5.107): the four generic-message methods
// `UserProfileModule` registers, the spawns that take them off this loop and the
// four reply packets their answers become. New methods of this row land there and
// not in this file, by the same rule the comment above gives for Q758's.
#[path = "circuit_profiles.rs"]
mod circuit_profiles;
// Q921: the (399) `UserInfoRequest` a viewer posts for its own
// preferences, and the (400) that answers it. The same rule as Q885's: the
// declarations, the packet arm in the decode chain and the serve loop's select
// arm are the whole of this file's edit, and the two methods land in the file
// named here.
#[path = "circuit_user_info.rs"]
mod circuit_user_info;

// Q917's outfit door: the `AgentIsNowWearing` (383) packet a viewer posts to say
// what it is wearing, and the post its rows become. The same rule the comment
// above Q758's gives: the declaration, the packet arm in the decode chain and
// the flush that takes the held post are the whole of this file's edit.
#[path = "circuit_now_wearing.rs"]
mod circuit_now_wearing;

// The order Q860's (178) gives the stored picks before the cut at 4389 takes its
// twenty: the culture order the pin's runtime answered, recorded, and the
// comparator that reads it. It is a table and one function rather than a bridge,
// so it sits beside the two and not inside either.
#[path = "pick_order.rs"]
mod pick_order;

const RESEND_AFTER: Duration = Duration::from_millis(1000);
const RESEND_INTERVAL: Duration = Duration::from_millis(100);
const PING_INTERVAL: Duration = Duration::from_secs(5);
const ACK_INTERVAL: Duration = Duration::from_millis(500);
const MAX_PENDING_ACKS: usize = 4096;
/// `LLUDPClient.DequeueOutgoing` sends only resends while more than this many
/// reliable packets wait for an ack.
const ACK_STALL: usize = 50;
/// `DeRezAction.TakeCopy`.
const DEREZ_TAKE_COPY: u8 = 1;
/// `DeRezAction.Take`.
const DEREZ_TAKE: u8 = 4;
/// `DeRezAction.Delete`.
const DEREZ_DELETE: u8 = 6;

/// One `HandlerDeRezObject` transaction still waiting for its packets.
struct DeRezCollect {
    seen: HashSet<u8>,
    ids: Vec<u32>,
}

/// Pending multi-packet `DeRezObject` transactions kept per circuit.
const MAX_DEREZ_TRANSACTIONS: usize = 8;

/// `HandlerDeRezObject` (`LLClientView.cs` 9218–9276). `PacketCount` of 1 or 0
/// acts at once. A larger count collects by `TransactionID`, ignores a repeated
/// `PacketNumber`, and returns the ids only when the current packet's count
/// has all arrived. A new transaction past `MAX_DEREZ_TRANSACTIONS` is refused
/// and not stored. One already in the map still accepts its remaining packets.
fn collect_derez(
    pending: &mut HashMap<Uuid, DeRezCollect>,
    transaction: Uuid,
    count: u8,
    number: u8,
    ids: Vec<u32>,
) -> Option<Vec<u32>> {
    if count <= 1 {
        return Some(ids);
    }
    if !pending.contains_key(&transaction) && pending.len() >= MAX_DEREZ_TRANSACTIONS {
        ferroan_diag::refuse(
            ferroan_diag::UDP_DEREZ_TRANSACTIONS,
            Kind::Hard,
            MAX_DEREZ_TRANSACTIONS as u64,
            pending.len() as u64 + 1,
            "udp",
        );
        return None;
    }
    let entry = pending.entry(transaction).or_insert_with(|| DeRezCollect {
        seen: HashSet::new(),
        ids: Vec::new(),
    });
    if !entry.seen.insert(number) {
        return None;
    }
    entry.ids.extend(ids);
    if entry.seen.len() >= usize::from(count) {
        pending.remove(&transaction).map(|done| done.ids)
    } else {
        None
    }
}
const ACKS_PER_PACKET: usize = 255;
/// Maximum unsent TeleportLocal replies per circuit, independent of Land and other Task traffic.
const MAX_PENDING_TELEPORTS: usize = 256;
/// A name reply is dropped when this many task packets already wait.
/// C#'s task outbox has no bound.
pub const MAX_NAME_REPLIES: usize = 1024;
/// The datagrams the task outbox holds waiting to be sent (`udp.task-outbox`).
/// C#'s outgoing queue bounds nothing
/// (`LLUDPServer.cs` 763-830 hands each datagram to `EnqueueOutgoing`), and
/// the reliable window's 256 cannot bound this one: a message that leaves as a
/// single datagram joins the outbox whatever room the window leaves, because
/// that is the entry the window's own sends already count slot by slot and
/// refusing it would drop the local teleport a backlog is queued behind
/// (`State::admits_whole`). While the task throttle stalls and
/// `State::drain_task` puts the head back, those replies otherwise accumulate
/// with no bound and no readout.
///
/// The count is [`MAX_NAME_REPLIES`]'s and not `MAX_UNACKED`'s so the two
/// bounds meet rather than compete: a name reply reaching 1,024 waiting
/// packets is dropped by `region.name-replies` first, and any other message
/// that would push the outbox past it is refused here. A smaller cap would
/// make that documented limit unreachable.
///
/// Five functions append to this queue and all five are inside the bound.
/// [`State::admits_whole`] gates the two reply paths, [`Self::enqueue_task`]
/// and [`Self::enqueue_forced_zerocode`]. The entity and avatar paths take the
/// window's remaining room for the bucket the message joins —
/// [`Self::bucket_room`] in the avatar path, which is [`Self::land_room`] for
/// the dwell reply the pin writes on the Land category and
/// [`Self::task_room`] for everything else, and the same subtraction written
/// out in [`Self::take_entity_updates`] — and so cannot exceed the window's
/// 256 on their own. The two are not pooled: a land-bound message is measured
/// against the land bucket and leaves this queue's count alone, which is what
/// `udp.task-outbox` and `udp.land-admission` each state for their own side.
/// [`State::drain_map_blocks`] consults neither: the name queue behind its
/// alert is bounded by `udp.map-name-queue` and not by the outbox, so it is
/// the last writer that could push past this bound on its own and it checks it
/// too.
const MAX_TASK_OUTBOX: usize = 1024;
/// The member rows one circuit may hold across every (366) answer waiting for
/// the task outbox (Q762, `udp.group-member-hold`). The figure is the store's
/// own: `groups.store-rows` refuses a member read past 100,000 rows, so one list
/// cannot exceed it and a cap of this circuit's on a **single** list would only
/// refuse a list the pin answers — the refusal Q824 took back off the service's
/// notice path, and the reason this module's `//!` carries no count of the
/// service's. What the figure bounds is the sum across the lists a circuit holds
/// at once, which is the number `client.group-requests` cannot: that id counts
/// bridges in flight and `request_group` releases the slot when the bridge
/// answers, before the blocks its answer became have left. A lone list is
/// admitted whatever its length, so the bound is soft and the pin's own absence
/// of one is what it stands in for.
const MAX_MEMBER_HELD_ROWS: usize = 100_000;
/// Group bridges one circuit may have in flight. C# runs the 386 handler on
/// the client's async job queue, bounded at 5000 jobs per client and dropped
/// past that (`JobEngine.cs` 66, 182–215). Every Ferroan bridge holds two
/// HTTP calls with 30 s timeouts, so the per-circuit cap is much tighter.
const MAX_GROUP_UPDATES: usize = 8;
/// The group request bridges one circuit may have in flight (Q758): the 368
/// activate, the 237 name lookup, the 375 title list and the 351 profile. C#
/// registers all four async (`LLClientView.cs` 8534 and 8680-8683) and runs
/// them on the client's `m_asyncPacketProcess` job queue, bounded at 5000 jobs
/// per client and dropped past that (`JobEngine.cs` 66, 182-215). Every Ferroan
/// bridge holds one or two HTTP calls with 30 s timeouts, so the per-circuit cap
/// is much tighter, and it counts a different queue from
/// [`MAX_GROUP_UPDATES`]: the 386's bound and its `client.group-updates` readout
/// are Q745's and stay as they are, so this is its own bound under its own id.
///
/// Q759's first FIX changed what the bound counts and not how many: the eight
/// requests are now taken by **one** worker per circuit in the order they came
/// in, as the pin's `m_asyncPacketProcess` engine does with its concurrency of
/// one (`JobEngine.cs` 71, 75-81, 246), and the figure is the depth of that
/// worker's queue as well as the count of requests admitted and not finished.
const MAX_GROUP_REQUESTS: usize = 8;
/// The parts one group request's answer may leave with (Q759 FIX 2). A create
/// that took answers at the three points `GroupsModule.CreateGroup` reaches:
/// the (340) at 1013, the 387 and the title at 1640-1649, and the membership
/// rows at 1552. Every other group request answers once.
///
/// The number is a property of the pin's method and not of anything a viewer
/// sends, so it bounds the channel the region's driver pushes its parts onto and
/// no packet. It gets no limit id and no readout of its own, and the region's
/// entry for this row says so: three is the most parts one create raises, so the
/// driver cannot find the channel full, the bound can never be hit, and a
/// readout that can never fire reports nothing. What can be hit is the queue in
/// front of it — `MAX_GROUP_REQUESTS` under `client.group-requests`, recorded at
/// `docs/limits/client.group-requests.md` — and that bound is reported.
pub const GROUP_ANSWER_PARTS: usize = 3;
/// The viewer's (169) bridges one circuit may have in flight (Q885, row P5.47d).
/// C# registers `PacketType.AvatarPropertiesRequest` async
/// (`LLClientView.cs` 8542, `new(HandleAvatarPropertiesRequest, true)`) and runs
/// it on the client's `m_asyncPacketProcess` job engine (555), bounded at 5000
/// jobs per client and dropped past that with a warning (`JobEngine.cs` 66,
/// 182-215) at a concurrency of one (71, 75-81, 246). Ferroan spawns each bridge
/// off the circuit loop and caps the four, because every one holds a post to the
/// frame thread that the frame answers on its own loop (D6) while the pin runs
/// these one at a time; a request past the cap is dropped with a readout and that
/// (169) gets no reply, which is the shape the pin's 5000-job drop has from the
/// viewer at a far tighter figure. The bound is
/// `client.avatar-properties`
/// ([docs/limits/client.avatar-properties.md](../../../docs/limits/client.avatar-properties.md)),
/// and it counts a queue of its own and not [`MAX_GROUP_REQUESTS`] or
/// [`MAX_PROFILE_REQUESTS`]: the pin's one engine carries all three, but each
/// answers from a different place — the groups connector, the profile service and
/// the frame — and a cap shared between them would let a flood of one take slots
/// the other two had not used. Four is Ferroan's own figure and not the pin's,
/// whose queue is 5000; unlike the three above, no bridge here holds an HTTP call
/// or a timeout, because the arm the pin answers from reads the scene and no
/// service (`UserProfileModule.cs` 1647-1655), so the cap is set by the frame post
/// and not by a remote peer.
const MAX_AVATAR_PROPERTIES: usize = 4;
/// The viewer's (26) picker jobs one circuit may have admitted and not yet
/// finished (Q920, row P6.46). C# registers `PacketType.AvatarPickerRequest`
/// async (`LLClientView.cs` 8567, `new(HandleAvatarPickerRequest, true)`) and
/// `ProcessPacketMethod` (777-791) puts the whole handler on the client's
/// `m_asyncPacketProcess` job engine (555) — the one engine Q860's fix already
/// gives this circuit, at a concurrency of one (`JobEngine.cs` 71, 75-81) over a
/// 5000-job `BlockingCollection` (66) that drops past its end with a warning the
/// caller discards (182-215).
///
/// So the job goes on [`AsyncEngine`]'s queue and not onto a spawned task as
/// [`MAX_AVATAR_PROPERTIES`] does: unlike the (169), whose NPC arm reads three
/// fields off a presence this region holds and calls no service
/// (`UserProfileModule.cs` 1647-1655), `UserManagementModule.GetUserData`
/// (`UserManagementModule.cs` 276-323 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`)
/// holds an HTTP post to the account service with a 30-second deadline and a
/// 1 MiB reply bound, and the pin runs it one at a time on the engine the (261)
/// methods share. A cap shared with the presence and profile rows would let a
/// flood of picker searches take slots those two had not used, so this counts its
/// own, and [`ASYNC_QUEUE`] is sized to hold all three.
///
/// Four is Ferroan's own figure and not the pin's, whose queue is 5000. A request
/// past the cap is dropped with a readout and that (26) gets no reply, which is
/// the shape the pin's 5000-job drop has from the viewer at a far tighter figure.
/// The pin has **no** refusal path at all — it queues and answers eventually —
/// and `docs/found/Q920.md` records the divergence. The bound is
/// `client.avatar-pickers`
/// ([docs/limits/client.avatar-pickers.md](../../../docs/limits/client.avatar-pickers.md)).
const MAX_AVATAR_PICKERS: usize = 4;
/// The datagrams one (26) reply may leave as (Q920). `LLClientView.SendAvatarPickerReply`
/// (`LLClientView.cs` 3096-3160 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`)
/// writes the whole reply into one `UDPPacketBuffer` by hand and flushes it every
/// time `pos` reaches `LLUDPServer.MAXPAYLOAD - 120`, 1080 (`LLUDPServer.cs`
/// 239 and the test at 3137), each flush leaving through `SendUDPPacket` on the
/// Task category (3110, 3141 and 3158). Nothing in the pin bounds how many
/// flushes one search makes: `UDPPacketBuffer.BUFFER_SIZE` bounds a segment and
/// not their number, and the list comes from the account service and the name
/// cache, cut only by `region.avatar-picker-rows`.
///
/// 256 is the arithmetic's own ceiling and no more. The widest row the (28) can
/// carry is 16 bytes of id, a one-byte length and 255 bytes of each name, 528
/// bytes, so from `pos = 43` the 1080 threshold fires after **two** rows and a
/// 500-row reply leaves 250 of them; the narrowest row, two empty names, is 18
/// bytes and 58 rows fit one flush, which leaves 9. 256 is above the widest case
/// and at the reliable window's reach ([`MAX_UNACKED`]), so it is a backstop and
/// not a cut: a reply that legal cannot reach it, and a future raise of
/// `region.avatar-picker-rows` or of the name width reports here rather than
/// growing the outbox silently. The outer bound is `udp.task-outbox`'s 1024,
/// which [`State::admits_whole`] checks for this reply as one whole message.
/// The bound is `client.avatar-picker-datagrams`
/// ([docs/limits/client.avatar-picker-datagrams.md](../../../docs/limits/client.avatar-picker-datagrams.md)).
const MAX_AVATAR_PICKER_DATAGRAMS: usize = 256;
/// The profile requests one circuit may have out at once (Q860): the
/// (261) `avatarclassifiedsrequest`, `avatarnotesrequest`, `avatarpicksrequest`
/// and `pickinforequest`. C# registers all four as generic-message handlers
/// (`UserProfileModule.cs` 433, 439, 440 and 445) and registers the *packet*
/// async: `PacketType.GenericMessage` sits in `m_staticHandlers` as
/// `new(HandleGenericMessage, true)` (`LLClientView.cs` 8536), so
/// `ProcessPacketMethod` (777-791) queues `HandleGenericMessage` onto the
/// client's `m_asyncPacketProcess` job engine at 786 and the packet thread goes
/// on with pings, ACKs, movement and `AgentUpdate`s. That engine is
/// `new JobEngine(name, name, 5000)` (555), whose third argument is the idle
/// timeout and which leaves `m_concurrency` at its default of 1 (`JobEngine.cs`
/// 71, 75-81), so the pin runs **one** generic message at a time per client: a
/// handler's JSON-RPC call holds that single worker for up to the ten seconds
/// `JsonRpcRequestManager.cs` 90 allows and every later message waits behind it,
/// and past the engine's `BlockingCollection<Job>` of 5000 (66) `QueueJob`
/// (182-215) refuses with a warning the caller discards. The four group requests
/// are registered `true` on that same engine too (8534 and 8680-8682), and so is
/// the (386) (8568), so a flood of generic messages starves group handling for
/// that client there.
/// Ferroan has no job engine for a circuit, so it gives one instead: a worker
/// task and a bounded queue, which runs the requests one at a time as the pin's
/// engine does and holds every one off the frame thread. One at a time is the
/// point and not a cost: the second request is not issued until the first has
/// answered, so two reads of one avatar on one circuit cannot overlap and an older
/// service response cannot land after a newer one to leave the region's cache
/// holding the stale list. This is how many the circuit may have admitted and
/// not yet finished, the worker's one place among them, and every one holds an
/// HTTP call with a ten-second timeout and a one-mebibyte reply bound. The count
/// is Ferroan's own and not the pin's, whose queue is 5000, and it is not added
/// to the groups' two. It is not added to [`MAX_GENERIC_REQUESTS`] either, which
/// counts the pin's other half of the same dictionary: since Q860's fix the two
/// rows share one queue and one worker, because that is what the pin's one engine
/// gives, and [`ASYNC_QUEUE`] is sized to hold both caps and Q920's third row,
/// [`MAX_AVATAR_PICKERS`]. Q861's four profile
/// writes count in the same eight as the four reads beside them, and not in a
/// ninth, because the pin registers all eight write events `doAsync: true` on
/// that same engine (`LLClientView.cs` 8544, 8570, 8713, 8714, 8723, 8725, 8727
/// and 8728). The bound and its readout are `client.profile-requests`
/// ([docs/limits/client.profile-requests.md](../../../../docs/limits/client.profile-requests.md));
/// the answers this row's jobs finish come back on the one channel [`ASYNC_QUEUE`]
/// sizes, and that channel's own bound is `client.async-answers`.
const MAX_PROFILE_REQUESTS: usize = 8;
/// The depth of the circuit's one generic-message engine (Q860) and of Q920's
/// third row on it: the queue the rows post jobs on, and the channel their
/// finished answers come back on. [`MAX_GENERIC_REQUESTS`] and
/// [`MAX_PROFILE_REQUESTS`] each cap the jobs of their own row that a circuit
/// may have admitted and not finished, and the caps added is what one channel
/// has to carry — Q861's four
/// writes count inside the profile cap rather than beside it — so the **job**
/// queue's `try_send` past its end cannot happen: an admitted job occupies a slot
/// of the same depth until the worker finishes it, and the count is raised before
/// the send and lowered after it.
///
/// The **answer** channel's can, and that is the bound Q860's review fix had to
/// give an id of its own rather than report under the rows above. The worker
/// lowers a row's count when it sends an answer and not when the serve loop drains
/// it, so a loop that is slow or stopped lets finished answers pile up while the
/// counts fall back, and a later job's answer then finds the channel full. Both
/// arms that report stay: a cap that moves without its queue must leave a readout
/// behind rather than turn a refusal into a silent drop.
///
/// Q920 added a third row to this queue, [`MAX_AVATAR_PICKERS`]: packet 26 is
/// registered async on the pin's same engine (`LLClientView.cs` 8567) and its
/// handler holds an HTTP post to the account service, so it queues here as the
/// (261) methods do and not on a spawned task. The depth is the three caps added.
const ASYNC_QUEUE: usize = MAX_GENERIC_REQUESTS + MAX_PROFILE_REQUESTS + MAX_AVATAR_PICKERS;
/// The `UUIDNameBlock` entries one `UUIDGroupNameRequest` (237) carries. The
/// pin's handler walks the packet's block list with no bound
/// (`LLClientView.cs` 8967-8981) and fires one event per entry, and on a remote
/// connector each entry becomes a group lookup, so an unbounded list is an
/// unbounded fan-out from one datagram. Ferroan's own bound under AGENTS.md
/// section 6; the pin has no counterpart, and the entry is
/// `docs/limits/client.group-names.md`.
const MAX_GROUP_NAMES: usize = 64;
/// The `GenericMessage` (261) jobs one circuit may have admitted and not yet
/// finished (Q862). C# registers 261 async (`LLClientView.cs` 8536) and runs
/// every method on the client's `m_asyncPacketProcess` job queue, bounded at
/// 5000 jobs per client and dropped past that (`JobEngine.cs` 66, 182-216). One
/// worker task per circuit drains them and carries each finished answer back
/// (`AsyncEngine`, [`spawn_async_engine`]), running one to completion before it
/// takes the next, and the one job this row admits today holds a
/// presence-service `getagents` call with a 30 s timeout and a 1 MiB reply
/// bound, so the per-circuit cap is much tighter and it counts its own
/// queue: `client.group-requests` and `client.group-updates` are Q758's and
/// Q745's and the three are never added together. `client.profile-requests` is
/// Q860's, and Q860's fix puts it on this same queue and this same worker,
/// because the pin's one engine carries both halves of the one dictionary and a
/// later presence request must not overtake an earlier profile read; the two
/// counts stay their own and are never added together.
const MAX_GENERIC_REQUESTS: usize = 8;
/// The 351's quiet window, `LLClientView.cs` 11889: a request for the group the
/// last one asked for, inside this long of its stamp, answers nothing.
const GROUP_PROFILE_QUIET: Duration = Duration::from_millis(10_000);
/// The rewind after a sent 352 reply, `LLClientView.cs` 11937-11938: the stamp
/// goes back seven seconds, so what is left of the window runs three seconds
/// from the reply rather than ten from the request.
const GROUP_PROFILE_REWIND: Duration = Duration::from_millis(7_000);
/// The (340) `ReplyData.Message` width: a `Variable 1` field's one-byte length
/// over 254 text bytes and the NUL. `LLClientView.SendCreateGroupReply` (4469)
/// writes the message through the one-argument `Utils.StringToBytes`, which caps
/// nothing, so Ferroan cuts to the width the template gives and reports it under
/// `client.group-reply-bytes`.
const GROUP_REPLY_TEXT_MAX: usize = 255;
/// The members one `GroupMembersReply` (367) carries, `LLClientView.cs`
/// 11954-11956: `blockCount = memberCount - indx`, cut to 25 when it is longer.
/// This is the pin's own number and not a bound of Ferroan's, so it carries no
/// limit id — nothing is refused at it, the list is simply cut there and the
/// cut walks to the end. The list's own bound is the store's, `groups.store-rows`
/// at 100,000 rows per read, which is what makes the block count finite: at most
/// 4,000 blocks one (366) can produce, and `docs/limits/groups.store-rows.md`
/// already carries the readout for the read that would pass it. Q824's row
/// records why no count of the service's sits on the member lists.
const GROUP_MEMBERS_BLOCK: usize = 25;
/// Home reads one circuit may have in flight (Q482c). The seat queue bounds
/// queued commands, but a drained command leaves the queue while its read
/// runs, so the concurrent-read count needs its own bound — the
/// [`MAX_GROUP_UPDATES`] shape. Sixteen is the seat queue's own number, far
/// past the pin's shape: `TeleportHome` runs synchronously on the caller's
/// thread, `llTeleportAgentHome` sleeps 5 s on every path
/// (`LSLSystemAPI.cs` 4452-4473) and the sibling bodies carry
/// `SlTeleportBurst = 4` (4383). A command past the cap is dropped with a
/// readout and no packet, the shape a connector exception's dropped command
/// already has (`EntityTransferModule.cs` 1722).
const MAX_HOME_READS: usize = 16;

/// Name reads running now for this circuit, against the region-by-name
/// lookup a `ServerTeleport::RegionName` spec needs (Q511). The same
/// argument as [`MAX_HOME_READS`']s applies one step further along the pin's
/// path: `Scene.RequestTeleportLocation`'s name overload runs
/// `GridService.GetRegionByName` synchronously on the caller's thread
/// (`Scene.cs` 5402-5409 at Pin10 `7dbaf74dd6`), which the `os*` region-name
/// bodies reach from `Util.FireAndForget`'s thread and not the script's
/// (`LSLSystemAPI.cs` 4531-4534), so Ferroan's circuit runs it off its own
/// loop and the queue's bound does not bound it either. Sixteen is the same
/// number and the same reasoning: the seat queue's, four times the pin's
/// `SlTeleportBurst = 4`.
const MAX_NAME_READS: usize = 16;

/// Landmark reads running now for this circuit, against the region-by-uuid
/// lookup a `ServerTeleport::Landmark` spec needs (Q482e). The same argument
/// as [`MAX_NAME_READS`']s applies one step further along the pin's path:
/// `EntityTransferModule.RequestTeleportLandmark` runs
/// `GridService.GetRegionByUUID(UUID.Zero, lm.RegionID)` synchronously on the
/// caller's thread (`EntityTransferModule.cs` 1652 at Pin10 `7dbaf74dd6`),
/// and that caller is the viewer's own packet thread — the module subscribes
/// the method to `OnTeleportLandmarkRequest` (539) and
/// `HandleTeleportLandmarkRequest` invokes it (`LLClientView.cs` 10754) — so
/// only that one viewer's packets can be reading at once. Ferroan's seat
/// decouples the frame's push from the loop's drain, the queue's bound does
/// not bound a drained read, and the circuit runs the read off its own loop
/// (D6), so the in-flight count needs its own bound. Sixteen is the seat
/// queue's own number and the two siblings', four times the pin's
/// `SlTeleportBurst = 4` (`LSLSystemAPI.cs` 4383). A command past the cap is
/// dropped with a readout and no packet.
const MAX_LANDMARK_READS: usize = 16;

/// Landmark asset reads running now for this circuit, against the
/// `TeleportLandmarkRequest` (65) the viewer opens a landmark teleport with
/// (Q916). The same argument as [`MAX_LANDMARK_READS`']s, one step earlier
/// along the pin's path: `HandleTeleportLandmarkRequest` runs
/// `c.m_assetService.Get(lmid.ToString())` synchronously on the viewer's own
/// packet thread (`LLClientView.cs` 10717 at Pin10
/// `7dbaf74dd6`) and the destination lookup it then invokes (10754) is
/// [`MAX_LANDMARK_READS`]'s. Ferroan's circuit runs both off its own loop
/// (D6), so neither the seat queue's bound nor the sibling's bound covers
/// them and each needs its own count. Sixteen is the three siblings' number
/// and four times the pin's `SlTeleportBurst = 4` (`LSLSystemAPI.cs` 4383).
/// A request past the cap is dropped with a readout and no packet.
const MAX_LANDMARK_ASSET_READS: usize = 16;

/// Region-handle reads running now for this circuit, against the
/// `RegionHandleRequest` (309) a viewer sends before it shows or uses a
/// landmark (Q916). `ServiceThrottleModule.OnRegionHandleRequest`
/// (`ServiceThrottleModule.cs` 107-134 at Pin10 `7dbaf74dd6`) queues the read
/// on its own processor job engine rather than running it on the packet
/// thread, so the pin already has one bound of its own here — a job per
/// request, drained by that engine's worker count — and this is the same
/// bound on the same shape. Sixteen, the four siblings' number. A request past
/// the cap is dropped with a readout and no packet, which is what the pin does
/// for a job its engine cannot queue: silence, and the viewer's own timeout.
const MAX_REGION_HANDLE_READS: usize = 16;

/// Region-handle replies held because the Land bucket had no room for them
/// (Q916). `LLClientView.SendRegionHandle` writes packet 310 on the Land
/// category (`LLClientView.cs` 3833 at Pin10 `7dbaf74dd6`) and
/// `LLUDPClient.EnqueueOutgoing` queues it there (`LLUDPClient.cs` 520), so
/// the reply waits behind the bucket's ack gate and LAND budget like every
/// other Land message. `pending_land` is that queue, and its own bound is the
/// room the reliable window leaves — the subtraction Q884 added, without which
/// a stalled ack backlog let the bucket grow to 4,096 datagrams against a 256
/// window. A reply refused there would be lost for good, because the viewer's
/// landmark list waits on it and no later acknowledgement brings it back, so
/// it waits in here instead and leaves when the bucket resumes.
///
/// Sixteen, the seat queue's own depth (`server_teleport::SERVER_TELEPORT_QUEUE`)
/// and the four siblings' number, so a stall that fills the hold fills it to the
/// depth the rest of this path is already bounded at. The cap is reachable: a
/// reply that leaves the seat's channel for here frees the slot that read was
/// holding, so reads keep being spawned and keep being answered while the hold
/// stays full.
///
/// The pin's Land outbox has no such cap — `EnqueueOutgoing` appends to
/// `m_packetOutboxes[Land]` for every valid category (`LLUDPClient.cs`
/// 517-521) and a stall only slows `DequeueOutgoing` — so this is a bound
/// Ferroan added, and AGENTS.md section 6 is what asks for it. A reply past it
/// is dropped with a readout (`udp.land-reply-hold`) rather than queued without
/// end; the viewer's landmark list waits out its own timeout for a reply that
/// never comes, which is the silence the pin gives a region whose handle read
/// answered nothing.
const MAX_HELD_LAND_REPLIES: usize = 16;

/// The depth the hold's refusal reports as the value that crossed the cap: the
/// cap, and the reply that arrived at a full hold. Its own entry under
/// `docs/limits/` names both figures — the cap is 16, and a reply past it "is
/// dropped and reported here with the cap plus one" (`udp.land-reply-hold.md`) —
/// and the saturation case in `circuit_tests.rs` asserts the two beside the loop
/// that reads them.
///
/// Naming the second figure is what makes it checkable, because the ring line
/// that carries it is not a witness this crate's test binary can take:
/// `ferroan_diag`'s log slot is keyed on the limit id alone and throttled at
/// `RATE_INTERVAL`, 60 seconds (`ferroan-diag/src/lib.rs` 27 and 507-522), and
/// this id reports a `delay` when the hold takes its first reply as well as a
/// `drop` when the hold is full, so which of the two lines reaches the ring is
/// the scheduler's and not the test's. The drop counter carries every refusal
/// whatever the ring does: the case counts those, and this const is the figure.
const LAND_HOLD_REFUSED_DEPTH: u64 = MAX_HELD_LAND_REPLIES as u64 + 1;

/// `[ClientStack.LindenUDP]` timing values. RTO settings use milliseconds in
/// Tranquillity configuration; inactivity settings use seconds. Zero RTO values
/// select the C# defaults before this configuration is constructed.
#[derive(Debug, Clone, Copy)]
pub struct CircuitTiming {
    pub default_rto: Duration,
    pub max_rto: Duration,
    pub ack_timeout: Duration,
    pub paused_ack_timeout: Duration,
}
impl Default for CircuitTiming {
    fn default() -> Self {
        Self {
            default_rto: RESEND_AFTER,
            max_rto: Duration::from_secs(3),
            ack_timeout: Duration::from_secs(60),
            paused_ack_timeout: Duration::from_secs(300),
        }
    }
}
impl CircuitTiming {
    pub fn valid(self) -> bool {
        [
            self.default_rto,
            self.max_rto,
            self.ack_timeout,
            self.paused_ack_timeout,
        ]
        .into_iter()
        .all(|value| !value.is_zero() && value <= Duration::from_millis(i32::MAX as u64))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CircuitExpect {
    pub agent_id: Uuid,
    pub session_id: Uuid,
    /// The generation the region's admission made for this circuit, which is
    /// what tells two circuits of one session apart: a replayed admission can
    /// preserve the Presence session id while replacing the circuit. The estate
    /// Experience delta carries this beside the session, so the region's
    /// dequeue-time liveness test and its flush's reply name the circuit the
    /// request arrived on and not merely its session
    /// (`EstateManagementModule.cs` 1271–1277, 1359–1360 and 1344–1345 at
    /// Pin10 `7dbaf74dd6`).
    pub generation: Uuid,
    pub circuit_code: u32,
    pub region_id: Uuid,
}

/// One validated root transition, before AgentMovementComplete is sent.
///
/// The region dispatcher completes its bounded Presence/GridUser work under
/// the accepted generation's lifecycle lock, then consumes this token. Dropping
/// the token also releases arrival: C#'s detectors do not turn service failures
/// into a failed movement. Dropping the circuit future cancels the continuation.
/// The token carries no credentials and is emitted at most once per circuit.
pub struct RootArrival {
    completed: oneshot::Sender<()>,
    /// The pose the frame stored for this transition. Login uses the arrival
    /// position. A return uses the hop completion.
    pub position: [f32; 3],
}

impl RootArrival {
    pub fn complete(self) {
        let _ = self.completed.send(());
    }
}

/// One `CompleteAgentMovement` packet whose circuit code matched, raised for
/// the region's arrival listener.
///
/// The pin raises `OnCompleteMovementToRegion` for every
/// `CompleteAgentMovement` whose `AgentData.CircuitCode` equals the view's
/// (`LLClientView.cs` 9456–9463): no root-or-child guard and no dedup, so a
/// view child's packet and a second root packet raise it too. The region's
/// Hypergrid arrival listener (`hg_arrival.rs`) runs here; its fetch consumes
/// the stored set, so a later firing finds the list empty exactly as the
/// pin's does (`OfflineIMService.cs` 116–117).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MovementComplete;

#[derive(Debug, thiserror::Error)]
pub enum CircuitError {
    #[error("udp: {0}")]
    Udp(#[from] io::Error),
    #[error("circuit inactivity timeout")]
    Timeout,
    #[error("reliable window is full ({0} unacked)")]
    TooManyUnacked(usize),
    #[error("packet exceeds the datagram limit")]
    TooLarge,
    /// A message the pin splits does not become datagrams: a variable block
    /// list past the count byte on one it does not split, or a fixed part at
    /// the split size. Each reports its own limit id before the circuit drops
    /// the message (Q884).
    #[error("message does not split: {0}")]
    Split(#[from] ferroan_protocol::split::SplitError),
    #[error("arrival position or look-at is not finite")]
    InvalidArrival,
    #[error("circuit timing must be positive and fit the C# millisecond clock")]
    InvalidTiming,
    #[error("circuit closed")]
    Closed,
    /// The source hop closed this circuit after a far teleport. No kick and no
    /// `DisableSimulator`: that close matches `Close(false, false)`.
    #[error("source child closed after a far teleport")]
    Departed,
    /// The frame thread refused the login pose or had already stopped.
    #[error("scene did not accept the login pose")]
    SceneInbound,
}

/// Pose posted for one login. A fresh root has identity body rotation, zero
/// velocity, no control flags, and the shipped draw distance of 255.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoginPose {
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub velocity: [f32; 3],
    pub control_flags: u32,
    pub draw_distance: f32,
}

/// Identity `(x, y, z, w)` before any `AgentUpdate`.
pub const LOGIN_ROTATION: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// `DefaultDrawDistance` when the viewer has not sent a far plane above 32.
pub const LOGIN_DRAW_DISTANCE: f32 = 255.0;

/// A same-region `TeleportLocationRequest` after the circuit accepted it.
/// The frame applies the landing. This post is one inbound slot.
#[derive(Clone, Copy, Debug)]
pub struct TeleportRequest {
    pub position: [f32; 3],
    pub look_at: [f32; 3],
    pub half_height: f32,
    pub default_landing: [f32; 3],
    pub size_x: f32,
    pub size_y: f32,
    pub flags: u32,
}

/// Position, look and flags the local-teleport packets use.
#[derive(Clone, Copy, Debug)]
pub struct SceneMove {
    pub position: [f32; 3],
    pub look_at: [f32; 3],
    pub flags: u32,
}

/// One decoded `AgentUpdate`. The frame applies the significance filters.
/// One inbound slot. `received` is the monotonic receive instant; the frame
/// reads its own clock from the same source.
#[derive(Clone, Copy, Debug)]
pub struct AgentMotionUpdate {
    pub received: std::time::Instant,
    pub sequence: u32,
    pub child: bool,
    pub in_transit: bool,
    pub body_rotation: [f32; 4],
    pub head_rotation: [f32; 4],
    pub state: u8,
    pub camera_center: [f32; 3],
    pub camera_at: [f32; 3],
    pub camera_left: [f32; 3],
    pub camera_up: [f32; 3],
    pub far: f32,
    pub control_flags: u32,
    pub flags: u8,
}

/// What the circuit asks the frame thread to do.
#[derive(Clone, Debug)]
pub enum SceneCall {
    /// Seat a login pose for chat. The actor waits for the arrival.
    /// The uuid is the circuit generation that owns the presence.
    Pose(LoginPose, Uuid),
    /// An arrival. An existing record keeps its position and gets an actor
    /// at rest; with none, this pose is stored with an actor. The avatar
    /// turns to the look `AgentMovementComplete` carries (`RotateToLookAt`),
    /// and the other viewers are told of it. One call.
    Arrive(LoginPose, [f32; 3]),
    /// The parcel element `sendClientInitialLandInfo` queues after
    /// `AgentMovementComplete` is sent (`ScenePresence.cs` 2441, then 2475).
    InitialLand,
    /// `ChatFromViewer` forwarded so distance uses the stored poses.
    Places(Vec<Uuid>),
    /// One `ChatFromViewer` line, listen half first (Q836, P4.F3.3a): the frame
    /// runs the region's one registration store over it on every channel and
    /// answers the poses [`SceneCall::Places`] would have answered, so the
    /// script hears the line before the avatars are served, in the pin's order
    /// (`ChatModule.cs` 160-187 at Pin10: the trigger at 164, the channel
    /// return at 167, the fan-out at 185). The answer is a
    /// [`SceneReply::Places`].
    ///
    /// A `ScriptDialogReply` (Q368) rides the same call. `HandlerScriptDialogReply`
    /// (`LLClientView.cs` 9107-9124 at Pin10 `7dbaf74dd6`) types the reply as
    /// one `OSChatMessage` and raises the same `OnChatFromClient`, so the two
    /// packets are one entry with a different `ChatTypeEnum` and no channel gate
    /// of their own; the reply carries `REGION_CHAT_TYPE` and the label the
    /// viewer pressed.
    ViewerChat(ferroan_scene::chat::ViewerChat, Vec<Uuid>),
    /// `TeleportLocationRequest` for this region. The frame owns the landing
    /// and adds `IsFlying` when the avatar flies.
    Teleport(TeleportRequest),
    /// `TeleportLureRequest`, the arrival half of a lure (Q863). The `LureID`
    /// is a fake parcel id the luring region packed with
    /// `Util.BuildFakeParcelID(handle, x, y, z)`
    /// (`Source/OpenSim.Framework/Util.cs` 2497-2507 at Pin10
    /// `7dbaf74dd6`); the frame unpacks it with the pin's non-validating
    /// five-argument read (`Util.cs` 2521-2528) and turns the handle and the
    /// three coordinates into the region's own server-teleport spec, so this
    /// post carries the two fields the packet's `Info` block has and nothing
    /// else. One inbound slot and no answer: `LureModule.OnTeleportLureRequest`
    /// (`Source/OpenSim.Region.CoreModules/Avatar/Lure/LureModule.cs` 192-201)
    /// returns void and every refusal is a teleport packet the circuit sends
    /// later.
    TeleportLureRequest { lure_id: Uuid, flags: u32 },
    /// Hop completion with the returning `UpdateAgent`.
    Complete(crate::return_hop::ReturnPose),
    /// `ScenePresence.Flying` and the pose `CopyTo` sends, for a source hop.
    Departure,
    /// `AgentUpdate`. One inbound slot, no answer. A refused post waits on
    /// the circuit (the latest only) and is posted again.
    AgentUpdate(AgentMotionUpdate),
    /// `SetAlwaysRun`. One inbound slot, no answer. A refused post waits on
    /// the circuit (the latest only) and is posted again first.
    AlwaysRun(bool),
    /// The region's own crossing state for this agent, raised when the hop
    /// starts and cleared when it settles whichever way the hop ends (Q511c).
    /// One inbound slot, no answer, the latest only, and posted behind any
    /// `AgentUpdate` the circuit is still holding. Neither transition waits on a
    /// movement update: a viewer that stops moving sends none, and the script
    /// door reads the flag in the window between the two.
    ///
    /// The second word is `ScenePresence.IsInLocalTransit`, which no packet
    /// carries and the region's transfer module writes alone
    /// (`EntityTransferModule.cs` 1006), and the `GroupMemberData` cap's guard
    /// reads it beside the first (`BunchOfCaps.cs` 2188-2189, Q762).
    InTransit(bool, bool),
    /// `AgentAnimation`: each block's id and `StartAnim`. One inbound slot,
    /// no answer. A refused post waits on the circuit, behind any animation
    /// post already waiting, and is posted again.
    AgentAnimation(Vec<(Uuid, bool)>),
    /// `AgentSetAppearance`: the visual parameters, baked texture entry and size
    /// (`Client_OnSetAppearance`). One inbound slot, no answer. A refused post
    /// waits on the circuit (the latest only) and is posted again, because a
    /// viewer sends its bake once and does not resend.
    SetAppearance(ferroan_scene::set_appearance::SetAppearanceInput),
    /// `AgentIsNowWearing`: the outfit the viewer says it is wearing, one row per
    /// `WearableData` entry in packet order (`Client_OnAvatarNowWearing`, Q917).
    /// One inbound slot, no answer. A refused post waits on the circuit and is
    /// posted again carrying every change the viewer made while it was full and
    /// not the newest packet alone, because a viewer sends the list once per
    /// outfit change and does not resend; `hold_together` in
    /// `circuit_now_wearing.rs` is the rule that keeps them apart by slot.
    NowWearing(Vec<ferroan_scene::now_wearing::Wearing>),
    /// `ViewerEffect` (packet 17, Q865): the sender's effect blocks, in packet
    /// order, which the frame walks the presences to decide who sees.
    /// `HandleViewerEffect` (`LLClientView.cs` 9026-9048) copies each block's
    /// six fields into a `ViewerEffectEventHandlerArg` and fires
    /// `OnViewerEffect`; `Scene.ProcessViewerEffect`
    /// (`Scene.PacketHandlers.cs` 493-529) is the walk, subscribed at
    /// `Scene.cs` 3720. One post, no answer, as the handler returns void — a
    /// full inbound queue drops it, the shape [`Self::PropertiesFamily`] takes,
    /// not the animation family's retry: an effect the viewer meant once is not
    /// owed again. The packet's `AgentData` carries both ids, so the general id
    /// check already covered the agent and the session, and the sender the frame
    /// excludes from its own walk is the circuit's authenticated one.
    ViewerEffect(Vec<ferroan_protocol::msgs::viewer_effect::Effect>),
    /// `RegionHandshakeReply`, which starts `SendInitialData`'s wait. One
    /// inbound slot, no answer. A refused post waits on the circuit.
    /// The `u32` is `RegionInfo.Flags`.
    HandshakeReply(u32),
    /// `ParcelPropertiesRequest`. The frame queues the elements, then answers.
    ParcelRequest(ParcelQuery),
    /// `RequestObjectPropertiesFamily`. One post, no answer. A full inbound
    /// queue drops it.
    PropertiesFamily { object_id: Uuid, request_flags: u32 },
    /// `ObjectSelect`. One post, no answer. A full inbound queue drops it.
    ObjectSelect(Vec<u32>),
    /// `DeRezObject` with destination Delete. `destination_id` is the packet's
    /// `DestinationID`: `CreateItemForObject` reads it for a delete twice
    /// (794–877), once as the guard on the second Trash lookup at 813–818 and
    /// once as the folder itself at 869–871 when the type lookup finds nothing.
    /// One post, no answer.
    DeRezDelete {
        destination_id: Uuid,
        local_ids: Vec<u32>,
    },
    /// `DeRezObject` with destination Take or TakeCopy. `take_copy` selects
    /// the action and `destination_id` is the packet's `DestinationID`, the
    /// folder a take uses when it is not zero. One post, no answer.
    DeRezTake {
        take_copy: bool,
        destination_id: Uuid,
        local_ids: Vec<u32>,
    },
    /// `ObjectAdd`. One post, no answer. A mismatched agent or session is dropped.
    ObjectAdd(AddedPrim),
    /// `RezObject` with `FromTaskID` zero: rez from the agent's own
    /// inventory. One post, no answer.
    RezObject(InventoryRez),
    /// `ImprovedInstantMessage` whose dialog is `InventoryOffered` (4)
    /// (Q625). One post, no answer. The module's other dialogs are
    /// [`Self::InventoryResponse`] (Q665), the group chat session's four are
    /// [`Self::GroupChat`] (Q753), the five private-message dialogs are
    /// [`Self::PrivateMessage`] (Q943) and the rest post nothing, as the pin's
    /// `switch` falls through for them.
    InventoryOffer(ferroan_scene::inventory_transfer::OfferPacket),
    /// `ImprovedInstantMessage` whose dialog is one of the module's other
    /// three arms — `InventoryAccepted` (5), `InventoryDeclined` (6),
    /// `TaskInventoryAccepted` (10) or `TaskInventoryDeclined` (11) (Q665).
    /// One post, no answer.
    InventoryResponse(ferroan_scene::inventory_transfer::ResponsePacket),
    /// `MoveInventoryItem` (268) (Q854): the blocks a viewer asked to move, in
    /// packet order, each with the folder it goes to and the new name. One
    /// post, no answer. The mover is the `agent` the circuit posts with — the
    /// circuit's own authenticated agent, which is what
    /// `LLClientView.HandleMoveInventoryItem` (10525-10545) passes to the
    /// `InventoryItemBase` it builds and what `Scene.MoveInventoryItem`
    /// (`Scene.Inventory.cs` 1685-1700) gives to `MoveItems` and to every
    /// `GetItem` read-back — and no block carries an agent id of its own.
    InventoryMove(ferroan_scene::inventory_ops::MoveItems),
    /// One of the three removal packets (Q855): `RemoveInventoryItem` (270),
    /// `RemoveInventoryFolder` (276) or `RemoveInventoryObjects` (284) — the
    /// folder and item ids the viewer asked to delete, each list in packet
    /// order and nil among it. One post, no answer: none of the pin's three
    /// handlers sends the viewer anything, and `Scene.RemoveInventoryItem`
    /// (`Scene.Inventory.cs` 1855-1863) and `Scene.RemoveInventoryFolder`
    /// (1871-1875) make one `DeleteItems` or `DeleteFolders` call each. The
    /// remover is the `agent` the circuit posts with — the circuit's own
    /// authenticated agent, which is what both scene methods pass as the
    /// principal, and no id in the post names an agent.
    InventoryRemove(ferroan_scene::inventory_ops::RemoveItems),
    /// `CreateInventoryItem` (305) (Q911): the one `InventoryBlock` the
    /// viewer sent, with the creation date captured where the packet is
    /// decoded, as `LLClientView.HandleCreateInventoryItem` (10411-10427)
    /// captures `Util.UnixTimeSinceEpoch()` where the handler runs (10426).
    /// One post and no answer on this channel: the answer is the region's —
    /// the frame seats the `UpdateCreateInventoryItem` (267) the worker's
    /// create earns, carrying the block's callback id back.
    InventoryCreate(ferroan_scene::inventory_ops::CreateItem),
    /// One of the four folder-family packets (Q911): `CreateInventoryFolder`
    /// (273), `UpdateInventoryFolder` (274), `MoveInventoryFolder` (275) or
    /// `PurgeInventoryDescendents` (285). One post, no answer: none of the
    /// pin's four scene methods (`Scene.PacketHandlers.cs` 639-735) sends the
    /// creator anything. The update and move posts carry their blocks in
    /// packet order and one job runs the walk, as the pin raises the event
    /// once per block and its scene method runs once per raise.
    InventoryFolder(ferroan_scene::inventory_ops::FolderOp),
    /// `UpdateInventoryItem` (Q912): every block of one packet, in packet order,
    /// each with the item id, the transaction id and the fourteen fields
    /// `LLClientView.HandleUpdateInventoryItem` (10479-10509) assigns. One post,
    /// but not one answer: the pin raises `OnUpdateInventoryItem` once per block
    /// and `Scene.UpdateInventoryItem` (`Scene.Inventory.cs` 1016-1166) runs per
    /// invocation, writing the item only inside its `NextPermissions != 0` block
    /// and sending a bulk element only on its two `sendUpdate` branches. The
    /// editor is the `agent` the circuit posts with — the circuit's own
    /// authenticated agent, which is the principal of the `GetItem` read at 1027
    /// and the agent whose ownership the item must match at 1030-1031 — and no
    /// block carries an agent id of its own.
    InventoryUpdate(ferroan_scene::inventory_ops::UpdateItems),
    /// `CopyInventoryItem` (Q912): every block of one packet, in packet order,
    /// each with the callback id, the source agent and item ids, the destination
    /// folder and the new name. One post, and one answer per block that is not
    /// refused: `Scene.CopyInventoryItem` (`Scene.Inventory.cs` 1592-1645) runs
    /// per invocation of the event `HandleCopyInventoryItem` (10511-10523) raises,
    /// and each call that is not refused answers with the new item's
    /// `SendInventoryItemCreateUpdate`. The copier is the `agent` the circuit
    /// posts with; `old_agent_id` is carried to be compared at 1620-1623 and not
    /// to be trusted, the read at 1605 using the circuit's agent.
    InventoryCopy(ferroan_scene::inventory_ops::CopyItems),
    /// `LinkInventoryItem` (Q912): the one block of one packet. A link is an item
    /// whose asset id slot holds the id of the item it links to, and outfits are
    /// made of them. One post and one answer when it is not refused:
    /// `Scene.HandleLinkInventoryItem` (`Scene.Inventory.cs` 1804-1848) runs the
    /// one invocation `HandleLinkInventoryItem` (10429-10442) raises, behind a
    /// `CanCreateUserInventory` test and a presence test, and answers with the
    /// link's `SendInventoryItemCreateUpdate`. The linker is the `agent` the
    /// circuit posts with, which is the principal of both tests.
    InventoryLink(ferroan_scene::inventory_ops::LinkItem),
    /// `ActivateGestures` (316) (Q929): the item ids the viewer asked to switch
    /// on, in packet order and nil among them. One post, no answer — the pin's
    /// `HandleActivateGestures` (`LLClientView.cs` 11504-11518) raises
    /// `OnActivateGesture` once per block and sends the viewer nothing, and
    /// `GesturesModule.ActivateGesture` (82-95) reads one row, sets bit 1 and
    /// writes it back per id. The activator is the `agent` the circuit posts
    /// with — the circuit's own authenticated agent, which is what the module
    /// passes as `GetItem`'s principal at 86 — and the packet's own `AssetID` is
    /// not carried: the pin's delegate names its two ids the wrong way round
    /// (`IClientAPI.cs` 406 against the call at 11514-11516) and its one
    /// subscriber reads only the id the packet calls `ItemID`.
    ActivateGestures(Vec<Uuid>),
    /// `DeactivateGestures` (317) (Q929): the same list over the same door for
    /// the packet whose block carries `ItemID` and `GestureFlags` alone
    /// (`message_template.msg` 7018-7021). Its delegate is named consistently at
    /// both ends (`IClientAPI.cs` 408, `GesturesModule.cs` 97) and clears bit 1
    /// at 104, so neither this packet's nor the one above's `GestureFlags` is
    /// read by the module either.
    DeactivateGestures(Vec<Uuid>),
    /// `ImprovedInstantMessage` whose dialog is one of a group chat session's
    /// four — `SessionAdd` (13), `SessionGroupStart` (15), `SessionSend` (17)
    /// or `SessionDrop` (18) (Q753). One post, no answer: what a session costs
    /// the viewer is two event-queue elements, and neither is a packet.
    GroupChat(crate::group_chat::Packet),
    /// `ImprovedInstantMessage` whose dialog is one of the five
    /// `InstantMessageModule.OnInstantMessage` admits — `MessageFromAgent` (0),
    /// `MessageFromObject` (19), `BusyAutoResponse` (20), `StartTyping` (41) or
    /// `StopTyping` (42) (Q943). One post, no answer: the module's only reply is
    /// the `BusyAutoResponse` packet it puts on the *sender's* feed when the
    /// message could not be delivered, and that is a packet and not a scene
    /// reply.
    PrivateMessage(crate::private_message::Packet),
    /// `ImprovedInstantMessage` whose dialog is `GroupNotice`, 32 (Q942). One
    /// post, no answer: the create path (`GroupsModule.cs` 427-533) stores a row
    /// and sends the members who accept notices an instant message each, and what
    /// the viewer that sent it gets back is either nothing at all — every refusal
    /// at 436, 442, 482 and 491 answers an alert, and 430, 448 and 475 answer
    /// nothing — or the notice the group now holds, which reaches it through the
    /// fan-out at 513-531 like every other member's.
    GroupNoticeSend(crate::group_notice_send::Packet),
    /// `ImprovedInstantMessage` whose dialog is `GroupNoticeInventoryAccepted`, 33,
    /// or `GroupNoticeInventoryDeclined`, 34 (Q771). One post carrying the dialog
    /// byte, as [`SceneCall::GroupChat`] carries its four: the pin reads the two in
    /// one `if`/`else if` chain (`GroupsModule.cs` 535 and 589) inside the one
    /// handler 342 is, and the region's port branches on the byte the same way.
    ///
    /// The post is not answered by a scene reply and is not silent to the viewer:
    /// 586 and 643 each send the viewer an inventory create-update for the copy, and
    /// 582 sends a refusal alert when the give answered null. Both travel the way
    /// every other viewer packet does — the frame's feed, from the region's worker —
    /// and not as this call's answer, so the answer is the post's own and the
    /// evidence is the datagrams.
    GroupNoticeAttachment(crate::group_notice_attachment::Packet),
    /// `ObjectName`. One post, no answer.
    ObjectName(Vec<(u32, String)>),
    /// `ObjectDescription`. One post, no answer.
    ObjectDescription(Vec<(u32, String)>),
    /// `ObjectSaleInfo`. One post carries every block in packet order: the
    /// addressed local id, the sale type and the price. The frame decides per
    /// block; the circuit reads no AgentData, because the pin's handler reads
    /// the client's own ids and `NeedValidateIDs` already dropped a mismatch
    /// before the handler.
    ObjectSaleInfo(Vec<(u32, u8, i32)>),
    /// `ObjectBuy`. One post carries every block in packet order: the
    /// addressed local id, the sale type and the price. Unlike the sale, the
    /// pin's handler passes the packet's own AgentData to the money module
    /// (LLClientView 11468–11473), and the module reads only the category —
    /// where a bought copy lands — and ignores the group, so the post carries
    /// the category. `NeedValidateIDs` already dropped a packet whose agent or
    /// session mismatched the circuit.
    ObjectBuy {
        category: Uuid,
        blocks: Vec<(u32, u8, i32)>,
    },
    /// `ParcelPropertiesUpdate` (Q647). The parcel's local id and the packet's
    /// fields as `LandUpdateArgs`, the pin's own handler builds them
    /// (`LLClientView.cs` 10908-10930). One post, no answer.
    ParcelPropertiesUpdate {
        local_id: i32,
        args: ferroan_scene::parcels::edit::LandUpdateArgs,
    },
    /// `ParcelBuy` (Q659). The packet's buy fields as `LandBuyArgs`, with the
    /// circuit's own agent id the way `HandleParcelBuyRequest`
    /// (`LLClientView.cs` 8958-8966) passes it; the five fields no input
    /// carries keep `LandBuyArgs`' defaults, the pin's field initializers
    /// (`EventManager.cs` 1115-1146). One post, no answer.
    ParcelBuy(ferroan_scene::parcels::buy::LandBuyArgs),
    /// `ParcelSetOtherCleanTime` (Q647). One post, no answer. The general id
    /// check already covered the agent and the session.
    ParcelSetOtherCleanTime { local_id: i32, seconds: i32 },
    /// `ParcelDwellRequest` (Q654). The parcel's local id — the one field
    /// `HandleParcelDwellRequest` (`LLClientView.cs` 11006-11009) reads; the
    /// packet's `ParcelID` is filled in on the sim and ignored. One post;
    /// the frame answers the seated viewer with the `ParcelDwellReply` or
    /// nothing. The general id check already covered the agent and the
    /// session, and the pin's handler makes no second check.
    ParcelDwellRequest { local_id: i32 },
    /// `ParcelDivide` (Q649). The selection's four bounds as whole metres, the
    /// way `HandleParcelDivide` (`LLClientView.cs` 10883-10890) rounds them.
    /// One post, no answer: the pin sends nothing back on a refusal.
    ParcelDivide {
        west: i32,
        south: i32,
        east: i32,
        north: i32,
    },
    /// `ParcelJoin` (Q650). The selection's four bounds as whole metres, the
    /// way `HandleParcelJoin` (`LLClientView.cs` 10892-10899) rounds them.
    /// One post, no answer: the pin sends nothing back on a refusal.
    ParcelJoin {
        west: i32,
        south: i32,
        east: i32,
        north: i32,
    },
    /// `ParcelInfoRequest` (Q701b). The requested parcel id, the one field
    /// `HandleParcelInfoRequest` reads (`LLClientView.cs` 10828-10836); the
    /// general id check already covered the agent and the session, and the
    /// answer is the `ParcelInfoReply` on the agent's feed. One post, no
    /// answer.
    ParcelInfoRequest(Uuid),
    /// `ParcelReturnObjects` (Q657): the parcel's local id and the packet's
    /// return type, the owner list and the task id list in packet order.
    /// `HandleParcelReturnObjects` (`LLClientView.cs` 10975-10990) reads all
    /// four and checks no AgentData id itself; the general `NeedValidateIDs`
    /// check already dropped a mismatched packet. Each list rides at most 255
    /// ids, the wire format's own u8 count, so the post copies a bounded
    /// list. One post, no answer.
    ParcelReturnObjects {
        local_id: i32,
        return_type: u32,
        owner_ids: Vec<Uuid>,
        task_ids: Vec<Uuid>,
    },
    /// `ParcelRelease` (Q746): the parcel's abandon. One post, no answer.
    /// The pin's `HandleParcelRelease` (`LLClientView.cs` 10963-10967) reads
    /// only `Data.LocalID` and checks no AgentData id itself; the general
    /// `NeedValidateIDs` check already dropped a mismatched packet.
    ParcelRelease { local_id: i32 },
    /// `ParcelReclaim` (Q746): the parcel's reclaim. One post, no answer.
    /// `HandleParcelReclaim` (`LLClientView.cs` 10969-10973) reads only
    /// `Data.LocalID`, as the release handler does.
    ParcelReclaim { local_id: i32 },
    /// `ParcelDeedToGroup` (Q746): the parcel's local id and the group it
    /// deeds to. One post, no answer. `HandleParcelDeedToGroup`
    /// (`LLClientView.cs` 12126-12133) returns before decoding while no
    /// groups module is registered (12128-12129), so the arm below checks
    /// the circuit's installed flag and drops the packet without it.
    ParcelDeedToGroup { local_id: i32, group_id: Uuid },
    /// `ParcelAccessListRequest` (Q651). The frame queues the two
    /// `ParcelAccessListReply` packets to this viewer, then answers. The pin's
    /// handler passes the packet's agent, session, flags and sequence to
    /// `SendAccessList`, which reads none of them (LandObject.cs 1075-1077);
    /// the general id check already covered the two ids.
    ParcelAccessRequest { local_id: i32 },
    /// `ParcelAccessListUpdate` (Q651). One post, no answer: the pin's update
    /// path sends no packet. Each entry is the block's `(ID, Time)`; the
    /// block's own flags never reach a stored entry (LandObject.cs
    /// 1157-1162). The general id check already covered the agent and the
    /// session, and the update's own gates run at the frame.
    ParcelAccessUpdate {
        flags: u32,
        transaction_id: Uuid,
        local_id: i32,
        entries: Vec<(Uuid, i32)>,
    },
    /// `ParcelBuyPass` (Q712). The parcel's local id, as
    /// `HandleParcelBuyPass` (`LLClientView.cs` 8946-8956) reads it: the
    /// handler invokes the scene with the circuit's own agent id as the
    /// target — never the packet's `AgentData.AgentID` — and the packet's
    /// `ParcelData.LocalID`. One post, no answer. The general id check
    /// already covered the agent and the session.
    ParcelBuyPass { local_id: i32 },
    /// `SetStartLocationRequest`, packet 324 (Q658b). The viewer's home
    /// position and look-at, as `HandleSetStartLocationRequest`
    /// (`LLClientView.cs` 9570-9594) reads them. Two of the handler's three
    /// readings are not here. The `255.5` sentinel is the Linden client
    /// limitation at 9577-9590, which substitutes the avatar's own
    /// coordinate for each sentinel axis before it invokes the event; the
    /// frame does that at the pose it froze, so the packet's raw pair is
    /// posted. The packet's `LocationID` reaches `ClientOnSetHome` as
    /// `flags` (`LandManagementModule.cs` 2646) and that handler's body never
    /// reads it. One post, no answer: the alert the handler owes the viewer
    /// comes back from the set-home worker through `Request::SetHomeAlert`.
    /// The general id check already covered the agent and the session.
    SetHome {
        position: [f32; 3],
        look_at: [f32; 3],
    },
    /// A viewer's `ModifyLand` packet's blocks (Q624), in packet order. The
    /// circuit applied `HandlerModifyLand`'s rules already: an empty
    /// `ParcelData` list returns (the pin, `LLClientView.cs` 9290-9291), and
    /// each block's brush size is the extended list's when it reaches that
    /// block, else the old viewer's fallback `1 << min(brush_size, 2)`
    /// (9298-9300). The pin's event also carries the block's `LocalID`, as
    /// `parcel_local_id` since Q728: the point branch reads it nowhere but the
    /// commented-out debug line at `TerrainModule.cs` 1377, and the flood's
    /// two arms turn on it — `-1` at 1471, any other id at 1485. One post, no
    /// answer: the pin's handler writes the heightmap, and the terrain check's
    /// patches answer through the land bucket.
    ModifyTerrain(Vec<ferroan_scene::BrushInput>),
    /// `ParcelSelectObjects` (Q705). The parcel's local id, the return type and
    /// the owner list, as `HandleParcelSelectObjects` (`LLClientView.cs`
    /// 10935-10949) reads them. One post, no answer. The general id check
    /// already covered the agent and the session.
    ParcelSelectObjects {
        local_id: i32,
        request_type: u32,
        return_ids: Vec<Uuid>,
    },
    /// `ParcelGodForceOwner` (Q706). The parcel's local id and the packet's new
    /// owner, which `LLClientView.HandleParcelGodForceOwner` (10957-10961) reads
    /// from `Data`. One post, no answer.
    ParcelGodForceOwner { local_id: i32, owner: Uuid },
    /// `ParcelGodMarkAsContent` (Q706). The parcel's local id, the one field
    /// `LLClientView.HandleParcelGodMarkAsContent` (8911-8920) reads. One post,
    /// no answer: the region resolves the mark's two existence tests before the
    /// frame sees it, because the account service and the groups connector are
    /// not the frame's to call.
    ParcelGodMark { local_id: i32 },
    /// `RequestGodlikePowers` (Q858), the (257) a viewer sends to toggle its
    /// own god mode. `godlike` is the packet's `RequestBlock.Godlike`, the one
    /// field `LLClientView.HandleRequestGodlikePowers` (11368-11378) reads
    /// past the two ids. The circuit's own agent travels beside it and not in
    /// the call, because the packet's `AgentData` already carried the agent and
    /// the session and the template's id check covers both
    /// (`message_template.msg` 5709-5720): that gate is the pin's own
    /// `NeedValidateIDs` check at 11372, and `GodsModule.cs` 164-165's second
    /// session comparison has no counterpart on this side
    /// (`docs/found/Q858.md`). One post, no answer: the pin's method returns
    /// `void` and the viewer hears the (258) on its own feed.
    RequestGodlikePowers { godlike: bool },
    /// `ParcelObjectOwnersRequest` (Q655): the parcel's local id. One post, no
    /// answer on the circuit — the reply is the requester's own avatar packet,
    /// and a refused caller gets nothing. The pin registers this handler
    /// `doasync` (`LLClientView.cs` 8630), so a post off the packet thread is
    /// the same shape; the general id check already covered the agent and the
    /// session, which the packet's `AgentData` carries at the two offsets the
    /// template marks.
    ParcelObjectOwners { local_id: i32 },
    /// `RezSingleAttachmentFromInv` (395, Q571e1): the item id the viewer asked
    /// to wear from its inventory and the `AttachmentPt` the packet carries with
    /// its `0x80` append bit still on, which the frame splits as
    /// `AttachmentsModule.cs` 796–797 does. The circuit's own agent travels
    /// beside it and not in the call, because the packet's `AgentData` already
    /// carried the agent and the session and the template's id check covers
    /// both (`message_template.msg` 8539–8558). One post, no answer:
    /// `HandlerRezSingleAttachmentFromInv` (`LLClientView.cs` 9382–9387) invokes
    /// `OnRezSingleAttachmentFromInv` and drops its `ISceneEntity`, and the
    /// module's handler (1429–1443) sends nothing itself.
    RezSingleAttachmentFromInv(Uuid, u8),
    /// `RezMultipleAttachmentsFromInv` (396, Q571e1): every `(item id,
    /// AttachmentPt)` pair the packet carries, in its own order. One post per
    /// packet and not per block, as `HandleRezMultipleAttachmentsFromInv`
    /// (`LLClientView.cs` 9389–9400) builds one list and invokes once; the
    /// module's handler (1445–1452) calls `RezMultipleAttachmentsFromInventory`
    /// (802–816), which loops the pairs at 813 and arms the save once at 815.
    /// `HeaderData.TotalObjects` is not carried: the pin's handler loops
    /// `rez.ObjectData` and never reads the count. One post, no answer.
    RezMultipleAttachmentsFromInv(Vec<(Uuid, u8)>),
    /// `FreezeUser` (Q658a): the packet's `Data.Flags` and `Data.TargetID`.
    /// `LLClientView.HandleFreezeUser` (8922-8932) reads no id of its own — it
    /// invokes the handler with `c.m_agentId` and those two fields — so the
    /// general id check is the whole of the session gate, and the pin's own table
    /// marks the handler `doasync` (8745). One post, no answer.
    ParcelFreeze { flags: u32, target: Uuid },
    /// `EjectUser` (Q658a): the same two fields, read by
    /// `LLClientView.HandleEjectUser` (8934-8944) and registered `doasync`
    /// (8746). One post, no answer.
    ParcelEject { flags: u32, target: Uuid },
    /// `ObjectAttach` (112, Q571c): the local id the viewer asked to wear, the
    /// packet's `AttachmentPoint` with its `0x80` append bit still on, and the
    /// circuit's own agent, which the frame reads as the wearer. One post, no
    /// answer, and one per packet and not per block: `HandleObjectAttach`
    /// (`LLClientView.cs` 9414–9422) reads `ObjectData[0]` and no later block,
    /// unlike `HandleObjectDrop` (9437–9448), which loops. The pin's
    /// `Client_OnObjectAttach` (`AttachmentsModule.cs` 1454–1503) invokes the
    /// module and sends nothing itself; its one packet is the `CanTakeObject`
    /// alert the frame writes.
    ObjectAttach { local_id: u32, point: u8 },
    /// `ObjectDeselect`. One post, no answer. A still prim sends no terse update.
    ObjectDeselect(Vec<u32>),
    /// `ObjectDrop` (114, Q571d): the local id the viewer dropped, and the
    /// circuit's own agent, which the frame reads as the wearer. One post, no
    /// answer: the pin's `Client_OnObjectDrop` (`AttachmentsModule.cs`
    /// 1537–1546) invokes the module and sends nothing itself, and the module's
    /// own replies are the frame's.
    ObjectDrop(u32),
    /// `ObjectDetach` (113, Q571h): the local id the viewer detached from its
    /// own attachment list, and the circuit's own agent, which the frame reads
    /// as the wearer. One post per block, as `HandleObjectDetach`
    /// (`LLClientView.cs` 9424–9435) loops, and no answer: the pin's
    /// `Client_OnObjectDetach` (`AttachmentsModule.cs` 1505–1516) invokes the
    /// module and sends nothing itself.
    ObjectDetach(u32),
    /// `DetachAttachmentIntoInv` (397, Q571h): the item id the viewer asked to
    /// detach an attachment into — a UUID, not a local id, which is the one
    /// field on this circuit the frame matches against the group's
    /// `FromItemID` — and the circuit's own agent. One post, no answer: the
    /// pin's `Client_OnDetachAttachmentIntoInv`
    /// (`AttachmentsModule.cs` 1518–1534) invokes the module and sends nothing
    /// itself. Unlike every other packet on this circuit the packet carries no
    /// `AgentData` block, so the template's id check does not cover it and the
    /// handler compares the agent itself (9408–9410); the arm does the same.
    DetachAttachmentIntoInv(Uuid),
    /// `MultipleObjectUpdate`. One post, no answer. The general id check already covered the agent and the session.
    MultipleObjectUpdate(Vec<ObjectEdit>),
    /// Texture, shape, extra parameters, click action or material. One post, no answer.
    PrimAppearance(Vec<AppearanceUpdate>),
    /// `ObjectFlagUpdate`. One object. An empty extra-physics block is the flag path.
    PrimFlags(FlagUpdate),
    /// `ObjectPermissions`. One post carries every block. A mismatched agent or session is dropped.
    PrimPermissions(Vec<PermissionUpdate>),
    /// `ObjectLink`. The first block is the parent and the rest the children,
    /// as `HandleObjectLink` reads them; a packet with fewer than two blocks
    /// posts nothing, its empty link being a no-op at the scene. One post, no
    /// answer.
    ObjectLink { parent: u32, children: Vec<u32> },
    /// `ObjectDelink`. Every requested id; the frame decides which is the
    /// root. One post, no answer.
    ObjectDelink(Vec<u32>),
    /// `ObjectGrab` (117, Q837): the viewer's hand on the object — the
    /// touched part's local id and the packet's first surface block when it
    /// carries one. `HandleObjectGrab` (`LLClientView.cs` 9890–9915) converts
    /// every `SurfaceInfo` block and the region's `ProcessObjectGrab`
    /// (`Scene.PacketHandlers.cs` 315–353) takes `surfaceArgs[0]` only, so
    /// the arm carries the first. The packet's grab offset is not carried:
    /// the pin's `OnObjectGrab` (`PhloxEngine.cs` 1115–1126) receives it and
    /// builds the detect params with `Vector3.Zero` anyway, and the drag
    /// movement that reads an offset is another row's, owned by none — the
    /// shape `ObjectOwner`'s unread `HeaderData.Override` takes. The general
    /// id check covers the agent and the session. One post, no answer: the
    /// pin's handler returns void.
    ObjectGrab {
        local_id: u32,
        surface: Option<ObjectSurface>,
    },
    /// `ObjectGrabUpdate` (118, Q837): the held drag's position update — the
    /// touched part's uuid, the position the packet names and its first
    /// surface block. The pin's `ProcessObjectGrabUpdate`
    /// (`Scene.PacketHandlers.cs` 355–398) computes the detect's grab offset
    /// as `pos - part.AbsolutePosition`, so the frame needs the position and
    /// resolves the part by the uuid; `GrabOffsetInitial` and
    /// `TimeSinceLast` are not carried — the movement that reads them
    /// (`CanMoveObject`/`GrabMovement`) is another row's, owned by none, as
    /// `ObjectGrab`'s offset is. One post, no answer.
    ObjectGrabUpdate {
        object_id: Uuid,
        grab_position: [f32; 3],
        surface: Option<ObjectSurface>,
    },
    /// `ObjectDeGrab` (119, Q837): the viewer let go — the touched part's
    /// local id and the packet's first surface block. `HandleObjectDeGrab`
    /// (`LLClientView.cs` 9946–9971) and `ProcessObjectDeGrab`
    /// (`Scene.PacketHandlers.cs` 400–429) read nothing else. One post, no
    /// answer.
    ObjectDeGrab {
        local_id: u32,
        surface: Option<ObjectSurface>,
    },
    /// `ObjectSpinStart` (120, Q859): the viewer's rotate-drag landing on the
    /// object — the grabbed part's uuid. `HandleObjectSpinStart`
    /// (`LLClientView.cs` 9973–9979) checks the packet's session and agent
    /// against the circuit's own and then invokes `OnSpinStart` with the
    /// `ObjectData.ObjectID` alone, so the arm carries the uuid and nothing
    /// else. The general id check covers the two ids the same way it covers
    /// the grab packets'. One post, no answer: the pin's handler returns void.
    ObjectSpinStart { object_id: Uuid },
    /// `ObjectSpinUpdate` (121, Q859): the held turn's rotation — the grabbed
    /// part's uuid and the absolute rotation the viewer wants.
    /// `HandleObjectSpinUpdate` (`LLClientView.cs` 9981–9990) does **not**
    /// check the session or the agent, and the rotation it reads through
    /// `GetAxisAngle` is only a commented-out log line, so the arm carries the
    /// packet's own quaternion in the wire's own order and field names and
    /// leaves the normalisation to the scene, as `SceneObjectPart`'s
    /// `RotationOffset` setter (`SceneObjectPart.cs` 1012–1016) does. One post,
    /// no answer.
    ObjectSpinUpdate { object_id: Uuid, rotation: [f32; 4] },
    /// `ObjectSpinStop` (122, Q859): the viewer let go of a rotate-drag — the
    /// grabbed part's uuid. `HandleObjectSpinStop` (`LLClientView.cs`
    /// 9992–9998) checks the session and the agent as `HandleObjectSpinStart`
    /// does. One post, no answer.
    ObjectSpinStop { object_id: Uuid },
    /// `ObjectDuplicate`. One post carries every block. `group_id` is the
    /// packet's raw group; the frame folds it through the membership cache as
    /// `IsGroupMember` does in the client. One post, no answer.
    ObjectDuplicate {
        group_id: Uuid,
        offset: [f32; 3],
        flags: u32,
        local_ids: Vec<u32>,
    },
    /// `ObjectOwner` (100, Q757): the header's `OwnerID` and `GroupID` and
    /// every `ObjectData.ObjectLocalID`, in packet order with duplicates kept.
    /// `HandleObjectOwner` (`LLClientView.cs` 11536–11547) collects the list
    /// the same way and hands the three to `Scene.ObjectOwner`, which
    /// `Scene.cs` 3660 subscribes; that body deduplicates the linksets,
    /// refuses a caller who is not a god and names an owner, and then walks
    /// the raw list once more for the asker's properties. `HeaderData.Override`
    /// rides the packet and no handler reads it, so it is not carried. The
    /// list rides the format's u8 count, so one post copies at most 255 ids.
    /// One post, no answer: the pin's handler returns void.
    ObjectOwner {
        owner_id: Uuid,
        group_id: Uuid,
        local_ids: Vec<u32>,
    },
    /// `EconomyDataRequest`. The frame queues the money module's
    /// `EconomyData` when the region registered it, and nothing when it did
    /// not. One post, no answer.
    EconomyDataRequest,
    /// `MoneyBalanceRequest`: the circuit's client session and the ids the
    /// packet claims. The frame answers with the module's reply or its
    /// mismatch alert. One post, no answer.
    MoneyBalance {
        client_session: Uuid,
        request_agent: Uuid,
        request_session: Uuid,
        transaction_id: Uuid,
    },
    /// `RequestPayPrice`: the packet's `ObjectData.ObjectID`, the part's
    /// full id. The frame answers with the root part's pay price, or
    /// nothing. One post, no answer.
    RequestPayPrice { object_id: Uuid },
    /// `AgentRequestSit` (Q198a): the viewer asks to sit on the part `target`
    /// at `offset`. The frame runs the sit pipeline and answers with the
    /// `AvatarSitResponse` on the viewer's feed. One post, no answer.
    SitRequest { target: Uuid, offset: [f32; 3] },
    /// `AgentSit` (Q198a): the viewer confirms the sit. `SendSitResponse`
    /// already seated the avatar inline, so this is the child and
    /// already-seated guards and nothing else. One post, no answer.
    AgentSit,
    /// `ScriptAnswerYes` (132, Q809): the granter's viewer answered a running
    /// script's `llRequestPermissions`. The three fields are the packet's own
    /// `Data` block — `TaskID`, `ItemID` and `Questions` — and the answering
    /// agent is the circuit's, not the packet's `AgentData`, which the pin
    /// ignores (`LLClientView.cs` 10121-10125 hands the three to the event and
    /// nothing else; `LSLSystemAPI.cs` 3317 writes `client.AgentId`). One post,
    /// no answer: the pin's handler returns void, and the grant and the
    /// `run_time_permissions` post are the script's own thread's business.
    /// The template carries no `ScriptAnswerNo` and the pin registers no other
    /// answer packet (8516 is the only registration), so a "no" arrives here
    /// as a `Questions` word lacking the requested bits.
    ScriptAnswer {
        task_id: Uuid,
        item_id: Uuid,
        questions: i32,
    },
    /// `GetScriptRunning` (243), the viewer's Running checkbox asking (Q846).
    /// The actor is the circuit's agent: the packet carries no `AgentData` at
    /// all, and the pin's `HandleGetScriptRunning` (`LLClientView.cs`
    /// 11481–11485) hands the client view `c` to the event, which
    /// `Scene.SubscribeToClientScriptEvents` wires to `Scene.GetScriptRunning`
    /// (`Scene.cs` 3700) and that forwards the client view on to the engine
    /// without reading an agent id (`Scene.Inventory.cs` 3576–3579) — unlike
    /// the write and the reset, which both read one (`Scene.Inventory.cs`
    /// 3563 and `Scene.PacketHandlers.cs` 487). One post, no answer down the
    /// channel: the reply leaves from inside the frame, as the region's event
    /// element where one is installed and as the viewer's own packet feed where
    /// none is, and a script the engine does not hold gets nothing.
    GetScriptRunning { object_id: Uuid, item_id: Uuid },
    /// `SetScriptRunning` (245), the viewer's Running checkbox written (Q846).
    /// The actor is the circuit's agent and not the packet's `AgentData`,
    /// which the pin never reads: `HandleSetScriptRunning` (11487–11491) hands
    /// the client view to the event and `Scene.SetScriptRunning`
    /// (`Scene.Inventory.cs` 3561–3574) takes `controllingClient.AgentId`. One
    /// post, no answer: a refusal is silent at the pin too.
    SetScriptRunning {
        object_id: Uuid,
        item_id: Uuid,
        running: bool,
    },
    /// `ScriptReset` (246), the script editor's reset (Q846). As
    /// [`SceneCall::SetScriptRunning`], the actor is the circuit's agent and
    /// the packet's `AgentData` is carried and not read
    /// (`LLClientView.cs` 11493–11497 over `Scene.PacketHandlers.cs`
    /// 480–491). One post, no answer.
    ScriptReset { object_id: Uuid, item_id: Uuid },
    /// `RequestMultipleObjects`. The frame queues a full update per known id.
    Objects(Vec<u32>),
    /// `AgentDataUpdateRequest`. The frame answers with the agent's active
    /// group for packet 387; a frame without the groups module answers
    /// [`SceneReply::Missing`] and the circuit sends nothing.
    AgentDataUpdateRequest,
    /// `GenericMessage` (261), the method name the packet's `MethodData.Method`
    /// carries read through [`ferroan_protocol::field_to_string`] and then
    /// `ToLower().Trim()` as `LLClientView.HandleGenericMessage`
    /// (`LLClientView.cs` 8990) reads it, and the packet's `ParamList`
    /// parameters in packet order, each read the same way (8997-9001).
    ///
    /// The region's dispatch is the handler table the pin's client builds, and
    /// Q860's four entries are the profile methods; a method the table does not
    /// hold posts nothing, as a dictionary lookup that misses does. The parameter
    /// count needs no bound of its own here: `ParamList` is a `Variable` block
    /// list inside a datagram `MAX_DATAGRAM` bounds, each parameter is a
    /// `Variable 1` field the packet's own length byte bounds to 255 bytes, and
    /// the pin's `foreach` (8997) allocates a list of the same length from the
    /// same packet.
    GenericMessage { method: String, args: Vec<String> },
    // Q861: the four profile writes whose whole handler is one JSON-RPC call to
    // the same `[UserProfiles] ProfileServiceURL` the four (261) reads above
    // already ride. `UserProfileModule.OnNewClient` subscribes all eight write
    // events (429-450) and the other four need the region's scene beside the
    // connector, so they are the proposed rest of the row. All eight are
    // registered `doAsync: true` on the one `m_asyncPacketProcess` engine
    // (`LLClientView.cs` 8544, 8570, 8713, 8714, 8723, 8725, 8727, 8728), so
    // these four go through the same worker and the same bound as the (261).
    /// `AvatarNotesUpdate` (177): the target and the notes the packet carries,
    /// through `HandleAvatarNotesUpdate` (12408-12414) into
    /// `UserProfileModule.NotesUpdate` (1440-1470).
    AvatarNotesUpdate(SceneAvatarNotes),
    /// `ClassifiedDelete` (46): the classified id the packet carries, through
    /// `HandleClassifiedDelete` (12323-12329) into `ClassifiedDelete` (828-860).
    ClassifiedDelete(Uuid),
    /// `ClassifiedInfoRequest` (43), Q921: the one classified id the packet
    /// carries, through `HandleClassifiedInfoRequest` (12289-12295) into
    /// `UserProfileModule.ClassifiedInfoRequest` (609-686). A **read**, and the
    /// one of the two viewer paths this row owes that is not a generic message:
    /// `OnNewClient` subscribes `OnClassifiedInfoRequest` at 435 in the same
    /// method as 428 and 429, so its gate is `ProfilesClient::subscribed()` and
    /// not `registered()`. Registered `doAsync: true` at 8712 on the same
    /// `m_asyncPacketProcess` engine, so it takes the same admission as the four
    /// writes above and the (261) reads, and [`SceneReply::ClassifiedInfo`] is
    /// its answer.
    ClassifiedInfoRequest(Uuid),
    /// `PickDelete` (186): the pick id the packet carries, through
    /// `HandlePickDelete` (12371-12375) into `PickDelete` (1352-1383). The one
    /// of the four whose success answers a packet — a (178) — so it is
    /// [`SceneReply::Picks`] and not [`SceneReply::Missing`].
    PickDelete(Uuid),
    /// `UpdateUserInfo` (401): the two preferences the packet carries, already
    /// reduced to a bool pair by `HandleUpdateUserInfo` (9556-9568), into
    /// `UserProfileModule.UpdateUserPreferences` (1487-1507).
    UpdateUserInfo(SceneUserInfo),
    /// `UserInfoRequest` (399): the asker's own three preferences, from a packet
    /// whose two ids no handler reads. `HandleUserInfoRequest` (9544-9554)
    /// passes the client alone into `UserProfileModule.UserPreferencesRequest`
    /// (1515-1533), which asks the profile service for that account and answers
    /// [`SceneReply::UserInfo`]. Registered async at 8569, so it rides the same
    /// queue, the same bound and the same one-at-a-time order as the four above.
    UserInfoRequest,
    /// `AvatarPropertiesUpdate` (174): the seven profile cells the packet
    /// carries, through `HandlerAvatarPropertiesUpdate` (9086-9105) into
    /// `UserProfileModule.AvatarPropertiesUpdate` (1759-1786) — the write, the
    /// cache flush at 1775-1783, and the (169) the module then re-enters on the
    /// same client (1785). Registered async at 8544, the first of the eight on
    /// the pin's one `m_asyncPacketProcess` engine, so it rides this same queue,
    /// this same bound and this same one-at-a-time order.
    AvatarPropertiesUpdate(SceneAvatarPropertiesUpdate),
    /// `ActivateGroup` (368), the group id the packet's `AgentData` carries.
    /// `GroupsModule.ActivateGroup` (788-799) stores the choice through
    /// `SetAgentActiveGroup` — whose refusal a non-member's activation ignores,
    /// so the read-back shows the unchanged active group — and then sends the
    /// agent's group data with `tellOthers` true, which is
    /// [`SceneReply::GroupUpdate`]. One post, one answer.
    ActivateGroup(Uuid),
    /// `UUIDGroupNameRequest` (237): the ids the packet's `UUIDNameBlock` list
    /// carries, in packet order, already cut to [`MAX_GROUP_NAMES`].
    /// `GroupsModule.HandleUUIDGroupNameRequest` (323-340) answers each with
    /// `SendGroupNameReply` (3595-3610), so one post answers the whole list
    /// and the circuit queues one 238 per entry.
    GroupNames(Vec<Uuid>),
    /// `GroupMembersRequest` (366): the group the packet asks about (Q762).
    /// `HandleGroupMembersRequest` (11941-11985) reads nothing from the packet
    /// beyond `GroupData.GroupID` and passes it straight to
    /// `IGroupsModule.GroupMembersRequest` (11948), so the reply echoes the
    /// packet's `GroupID` and `RequestID`, which the circuit keeps. One post, one
    /// answer carrying the whole member list; the blocks of 25 are the circuit's
    /// (`LLClientView.cs` 11954-11956).
    GroupMembers(Uuid),
    /// `GroupProfileRequest` (351): the group the packet asks about. The
    /// circuit reads the ten-second suppression before it posts, as the pin's
    /// handler does (11888-11889).
    GroupProfile(Uuid),
    /// `GroupTitlesRequest` (375): the group the packet asks about. The reply
    /// echoes the packet's own `GroupID` and `RequestID`, which the circuit
    /// keeps, so neither rides here.
    GroupTitles(Uuid),
    /// `CreateGroupRequest` (339): the name
    /// `HandleCreateGroupRequest` (`LLClientView.cs` 12070-12086) reads and
    /// the seven settings both `GroupData` blocks carry.
    /// `GroupsModule.CreateGroup` (968-1022) checks the duplicate name and
    /// then the create level, calls the service, and answers with the (340)
    /// `SendCreateGroupReply` (4469-4481) builds — and, on a create that took,
    /// with the group data `SendAgentGroupDataUpdate` (1529-1556) sends next.
    /// The packet's `AgentData.AgentID` is the circuit's own agent and does
    /// not ride here, as `valid_packet_ids` already checked it.
    CreateGroup {
        name: String,
        settings: SceneGroupSettings,
    },
    /// `UpdateGroupInfo` (341): the group
    /// `HandleUpdateGroupInfo` (12088-12103) reads and the seven settings.
    /// `GroupsModule.UpdateGroupInfo` (949-958) calls the service and alerts
    /// only on a false return.
    UpdateGroupInfo {
        group: Uuid,
        settings: SceneGroupSettings,
    },
    /// `SetGroupAcceptNotices` (370): the group and the two flags
    /// `HandleSetGroupAcceptNotices` (12105-12115) reads.
    /// `GroupsModule.SetGroupAcceptNotices` (960-966) stores both through
    /// `UpdateMembership` and sends no packet, so the answer is the pin's own
    /// silence and the circuit queues nothing for it.
    SetGroupAcceptNotices {
        group: Uuid,
        accept_notices: bool,
        list_in_profile: bool,
    },
    /// `GroupNoticesListRequest` (58): the group whose notices the packet asks
    /// for. `HandleGroupNoticesListRequest` (`LLClientView.cs` 12135-12167)
    /// reads `Data.GroupID` alone and invokes the module's
    /// `GroupNoticesListRequest` (1024-1039), which tests no membership at all —
    /// the pin's own un-actioned "ToDo: check if agent is a member of group and
    /// is allowed to see notices?" at 1028 — so the post carries the group and
    /// nothing else, and the (59) echoes the requester and the group back.
    GroupNoticesList(Uuid),
    /// `GroupNoticeRequest` (60): the notice the packet asks for.
    /// `HandleGroupNoticeRequest` (12169-12176) reads `Data.GroupNoticeID` and
    /// invokes `GroupsModule.GroupNoticeRequest` (1144-1151), which builds the
    /// `GroupNoticeRequested` instant message and hands it to
    /// `OutgoingInstantMessage` (1656-1665). The region answers this post with
    /// no packet of its own: the message leaves on the instant-message door.
    GroupNotice(Uuid),
    /// `GroupAccountSummaryRequest` (353): the group the packet asks about.
    /// `HandleGroupAccountSummaryRequest` (`LLClientView.cs` 11833-11837)
    /// reads `AgentData.GroupID` alone — the `MoneyData` block's `RequestID`,
    /// `IntervalDays` and `CurrentInterval` never ride the event — and invokes
    /// `OnGroupAccountSummaryRequest`, which no module subscribes at Pin10
    /// `7dbaf74dd6`, so the region answers the post with nothing.
    GroupAccountSummary(Uuid),
    /// `GroupAccountDetailsRequest` (355): `HandleGroupAccountDetailsRequest`
    /// (11827-11831) reads `AgentData.GroupID` and `MoneyData.RequestID` and
    /// invokes `OnGroupAccountDetailsRequest` with the client's own session
    /// as well, which the circuit already holds. The event has no subscriber
    /// at Pin10, so the post carries the two ids the event would have been
    /// given and the region answers nothing.
    GroupAccountDetails { group: Uuid, request_id: Uuid },
    /// `GroupAccountTransactionsRequest` (357): the two ids
    /// `HandleGroupTransactionsDetailsRequest` (11839-11844) reads for
    /// `OnGroupAccountTransactionsRequest`, the same shape as the details
    /// request above.
    GroupAccountTransactions { group: Uuid, request_id: Uuid },
    /// `GroupActiveProposalsRequest` (359): `HandleGroupActiveProposalsRequest`
    /// (11821-11825) reads `GroupData.GroupID` and `TransactionData.TransactionID`
    /// for `OnGroupActiveProposalsRequest`.
    GroupActiveProposals { group: Uuid, transaction_id: Uuid },
    /// `GroupVoteHistoryRequest` (361): the two ids
    /// `HandleGroupVoteHistoryRequest` (11815-11819) reads for
    /// `OnGroupVoteHistoryRequest`, the same shape as the proposals request
    /// above.
    GroupVoteHistory { group: Uuid, transaction_id: Uuid },
    /// The title `GroupsModule.SendScenePresenceUpdate` (1507-1527) stores on
    /// the presence and broadcasts: not a packet of its own, and posted by the
    /// circuit between the two packets an activate answers with, where the pin
    /// runs it. One post, no answer worth sending.
    GroupTitle(String),
    /// The group `LLClientView.SendAgentDataUpdate` (3164-3168) caches into
    /// `m_activeGroupID` on its way out, posted by [`Self::send_agent_data_update`]
    /// for the frame to store on the presence (Q762). The cap's zero-id fallback
    /// reads that word back at `BunchOfCaps.cs` 2210 as
    /// `sp.ControllingClient.ActiveGroupId` and makes no service call for it, and
    /// the frame holds no client, so the circuit — which is the `LLClientView` —
    /// posts the value it was handed and the region stores it. Not a packet of
    /// its own, and posted beside [`Self::GroupTitle`] because the pin's two
    /// writes ride the one send. One post, no answer worth sending.
    ActiveGroup(Uuid),
    /// `AvatarPropertiesRequest` (169) for one avatar (Q885, row P5.47d):
    /// `HandleAvatarPropertiesRequest` (`LLClientView.cs` 9060-9064) reads the
    /// packet's `AgentData.AvatarID` alone and raises
    /// `OnRequestAvatarProperties`, which `UserProfileModule` answers with
    /// `RequestAvatarProperties` (1629). The arm at 1647-1655 answers a root NPC
    /// this region holds from the bot's own fields and no service call, so this
    /// is a frame-owned call and not a bridge one: the answer is
    /// [`SceneReply::NpcProfile`] for a bot and [`SceneReply::Missing`] for every
    /// other id, which is the pin's fall-through past 1655 to the profile service
    /// and Ferroan's nothing on this route. One post, two packets.
    AvatarProperties { target: Uuid },
    /// `GenericMessage` (261) with the method `requestonlinenotification`
    /// (Q862): the parameters the packet's `ParamList` carries, as the text
    /// `Util.FieldToString` reads them, in packet order and unparsed.
    /// `PresenceModule.OnRequestOnlineNotification` (116-146) hands that text
    /// straight to the presence service (124) and parses a uuid only from what
    /// comes back (131) and from the parameters after it (137), so the service
    /// is asked about a parameter that is not a uuid and the whole message then
    /// goes unanswered. One post answers the whole list and the circuit queues
    /// one (322) and one (323).
    RequestOnlineNotification(Vec<String>),
    /// `ImprovedInstantMessage` (254) whose `MessageBlock.Dialog` is
    /// `InstantMessageDialog.FriendshipOffered` (38, Q914): the offer a viewer
    /// raises, which `FriendsModule.OnInstantMessage` (`FriendsModule.cs`
    /// 667-696 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) answers
    /// through the `OnInstantMessage` subscription `OnNewClient` makes at 354.
    /// One post, no answer: the handler returns `void`, the alert at 684 and the
    /// message at 966 both go out through the frame, and the caller's circuit
    /// writes nothing.
    ///
    /// Two of the packet's fields are not here because the region overwrites
    /// both before the message goes out (`ForwardFriendshipOffer` 702-703):
    /// `MessageBlock.ID` becomes the offerer's own id and `FromAgentName`
    /// becomes the account's name for them.
    FriendshipOffer(crate::friends::Packet),
    /// `AcceptFriendship` (297) (Q914): `HandlerAcceptFriendship`
    /// (`LLClientView.cs` 9151-9167), registered async at 8547, raising
    /// `OnApproveFriendRequest` with the packet's `TransactionBlock.TransactionID`
    /// and the `FolderData` list it collects. One post, and the answer is the
    /// (322) `AddFriendship` writes at 757.
    ///
    /// The list is not here: its only reader is the `ICallingCardModule` a
    /// Ferroan region does not register, so `ccm?.CreateCallingCard` (745)
    /// is a no-op and the folders have no destination. `docs/found/Q914.md`
    /// records the count the pin collects with no cap.
    FriendshipAccept { friend: Uuid },
    /// `DeclineFriendship` (298) (Q914): `HandlerDeclineFriendship`
    /// (`LLClientView.cs` 9169-9173), registered async at 8548, raising
    /// `OnDenyFriendRequest` with the same field and `null` for the folders. One
    /// post, and the answer is empty: `OnDenyFriendRequest` (775-802) returns
    /// `void`, sends the caller no packet and the message at 1004 goes out
    /// through the frame.
    FriendshipDecline { friend: Uuid },
    /// `EstateOwnerMessage` with the method `setregioninfo`, the nine
    /// arguments converted at the circuit (LLClientView.cs 11030–11038). One
    /// post, no answer. The region gates it, writes the settings, stores the
    /// row and fans the packet out; a refused post waits on nothing.
    SetRegionInfo(crate::estate_owner_message::SetRegionInfoMessage),
    /// `EstateOwnerMessage` with the method `texturedetail` (Q621), one post
    /// per packet carrying every parameter block the pin's `foreach`
    /// (LLClientView.cs 11059–11070) converted, in order. The region gates the
    /// post, reads the requesting viewer's terrain-PBR flag and writes each
    /// block; an empty post is never made, because the pin's walk fires no
    /// event for no blocks.
    SetTerrainTextures(Vec<crate::estate_owner_message::TerrainTextureMessage>),
    /// `EstateOwnerMessage` with the method `textureheights` (Q621), the same
    /// shape for 11077–11089.
    SetTerrainHeights(Vec<crate::estate_owner_message::TerrainHeightsMessage>),
    /// `EstateOwnerMessage` with the method `setregionterrain` (Q622), the
    /// nine arguments of `SetRegionTerrainSettings`
    /// (`EstateManagementModule.cs` 720–723) converted at the circuit
    /// (LLClientView.cs 11106–11114). One post, no answer, and a packet whose
    /// length is not nine posts nothing (11098–11101). The region gates it,
    /// clamps and writes the three water and limit fields, runs `SetWaterLevel`
    /// when physics is on and the height changed (747–748) and fans `RegionInfo`
    /// out to every client (753); the handshake is not sent on this path.
    SetRegionTerrain(crate::estate_owner_message::RegionTerrainMessage),
    /// `EstateOwnerMessage` with the method `refreshmapvisibility`
    /// (LLClientView.cs 11290–11316), which reads no field of the packet
    /// beyond the method name. One post, no answer. The region gates it on
    /// the estate command, then the frame runs the world map module check,
    /// the shared two-minute cooldown and the regeneration, answering with
    /// the case's alert to this client; a refused post waits on nothing.
    RefreshMapVisibility,
    /// `EstateOwnerMessage` with the method `estatechangecovenantid` (Q724),
    /// one post per packet carrying every parameter block the pin's `foreach`
    /// (LLClientView.cs 11140–11144) converted to a covenant id, in order. The
    /// region gates the post on the estate command, stamps the pin's
    /// `Util.UnixTimeSinceEpoch()` once for the packet, writes the settings and
    /// stores the row; viewers in the region are not pushed. An empty post is
    /// never made, because the pin's walk fires no event for no blocks; a
    /// refused post waits on nothing.
    ChangeEstateCovenant(Vec<Uuid>),
    /// `EstateCovenantRequest` (203, Q724): the viewer asks for the estate's
    /// covenant. `HandleEstateCovenantRequest`
    /// (EstateManagementModule.cs 1922–1924) reads no field of the packet and
    /// checks no permission — any client may request the reply — so the
    /// circuit posts the request as received and the region answers with the
    /// `EstateCovenantReply` on this client's feed. One post, no answer; a
    /// refused post waits on nothing.
    EstateCovenantRequest,
    /// A viewer's `RequestRegionInfo` (141), the Region tab's read (Q714).
    /// `HandleRequestRegionInfo` (`LLClientView.cs` 11352-11356) casts the
    /// packet to read its `AgentData` and then invokes `OnRegionInfoRequest`
    /// with the client and nothing else, so no field of the packet reaches the
    /// region: the reply is built from the region's own live model. The
    /// template gives this message an `AgentData` block with both ids, so
    /// `NeedValidateIDs` is true and `valid_packet_ids` above already dropped
    /// a packet whose agent or session is not this circuit's. One post, no
    /// answer: the frame's `RegionInfo` packet is the reply and goes to this
    /// viewer alone.
    RequestRegionInfo,
    /// `EstateOwnerMessage` with the method `setregiondebug`, the three words
    /// converted at the circuit (LLClientView.cs 11207–11209) (Q741). The
    /// region gates it, stores the three `RegionSettings` disable flags, moves
    /// `Scene.ScriptsEnabled` and reaches the frame's estate debug request.
    /// Unlike [`SceneCall::SetRegionInfo`], which queues and answers at once,
    /// this one is awaited on the circuit's task: the frame owns the three
    /// flags, so the work *is* the answer. Nothing goes back to the viewer.
    SetRegionDebug(crate::estate_owner_message::RegionDebugMessage),
    /// `EstateOwnerMessage` with the method `texturecommit` (Q623,
    /// LLClientView.cs 11092–11094), which reads no field of the packet beyond
    /// the method name and carries no estate gate, unlike `texturedetail` and
    /// `textureheights`. One post, no answer. The pin fires
    /// `OnCommitEstateTerrainTextureRequest` into an empty handler
    /// (EstateManagementModule.cs 715–718, subscribed at 2339): the commit
    /// changes no setting and resends no handshake, and the region's arm is
    /// that empty handler.
    CommitEstateTerrainTexture,
    /// `EstateOwnerMessage` with the method `estateaccessdelta`, the invoice,
    /// access type and target user converted at the circuit (LLClientView.cs
    /// 11148–11152, Q617). One post, no answer. The region runs the gates,
    /// the owner drop and the manager list, and answers the requesting client
    /// with the alert or the `setaccess` reply the pin sends; a refused post
    /// waits on nothing.
    EstateAccessDelta(crate::estate_owner_message::EstateAccessDeltaMessage),
    /// `EstateOwnerMessage` with the method `estateexperiencedelta`, the
    /// invoice, access type and experience converted at the circuit
    /// (LLClientView.cs 11156–11164, Q720). One post, no answer. The region
    /// runs the same outer gate as [`SceneCall::EstateAccessDelta`] and the
    /// estate module's own worker's recheck behind it, has **no owner drop** —
    /// `HandleEstateAccessDeltaRequest`'s owner return (EstateManagementModule.cs
    /// 816–817) has no counterpart in `handleEstateExperienceDeltaRequest`
    /// (1283–1299) — and answers the requesting client with the alert or the
    /// `setexperience` reply the pin sends; a refused post waits on nothing.
    ///
    /// The second field is **not** part of the packet: it is this circuit's own
    /// identity — the session id and the generation, in a
    /// [`ferroan_scene::EstateExperienceCircuit`] — which the packet never
    /// carries and which the pin's request holds beside it instead:
    /// `EstateExperienceDeltaRequest` carries `public IClientAPI remote_client;`
    /// (`EstateManagementModule.cs` 1271–1277 at Pin10 `7dbaf74dd6`), so its
    /// dequeue liveness test (1359–1360) and its flush's reply (1344–1345) both
    /// reach the connection the request arrived on and not merely the agent.
    /// Carrying the circuit keeps that: a viewer who logs out and back in while
    /// one of its edits is queued meets a replacement session at consumption,
    /// and the pin discards the old request there rather than applying it and
    /// answering the new connection under the old invoice. The generation rides
    /// beside the session because a replayed admission can preserve the session
    /// id and still replace the circuit, and a session-only answer would let
    /// the retired circuit's queued edit through onto its replacement.
    EstateExperienceDelta(
        crate::estate_owner_message::EstateExperienceDeltaMessage,
        ferroan_scene::EstateExperienceCircuit,
    ),
    /// `EstateOwnerMessage` with the method `terrain` whose first parameter
    /// block is `bake` (Q739, LLClientView.cs 11235–11262): the viewer's
    /// terrain tool asks for the bake. The case carries no field beyond the
    /// name and the one parameter — `InterfaceBakeTerrain(null)` drops what
    /// it is not given (TerrainModule.cs 1553) — and the gate is the
    /// region's, the packet's `CanIssueEstateCommand(agentId, false)` at
    /// 11236 ahead of the handler's owner gate (1551). One post, no answer:
    /// the pin's delegate returns nothing to the viewer. The case's
    /// `download filename` parameter is Q737's, which posts
    /// [`SceneCall::RequestTerrain`] beside this, and its `upload filename`
    /// parameter is Q738's, which posts [`SceneCall::UploadTerrain`] below.
    BakeTerrain,
    /// `EstateOwnerMessage` with the method `terrain` whose first parameter
    /// block is `download filename` and whose second carries the viewer's own
    /// file name (Q737, LLClientView.cs 11247-11250): the viewer's terrain
    /// tool asked to download this region's terrain. The post carries that
    /// file name, which the region echoes back as the download's viewer-side
    /// name; the gate is the region's, the packet's
    /// `CanIssueEstateCommand(agentId, false)` at 11236 — the download's only
    /// one, since `HandleTerrainRequest` (`EstateManagementModule.cs`
    /// 1858-1891) runs no owner gate, unlike the bake's (`TerrainModule.cs`
    /// 1551). One post, no answer: the pin's delegate returns nothing to the
    /// viewer, and the download's alerts and `InitiateDownload` come back on
    /// the viewer's feed.
    RequestTerrain(String),
    /// `EstateOwnerMessage` with the method `terrain` whose first parameter
    /// block is `upload filename` and whose second carries the viewer's own
    /// file name (Q738, LLClientView.cs 11252-11255): the viewer's terrain tool
    /// asked to upload a terrain file into this region. The post carries that
    /// file name, which the region passes to the upload machine whole and which
    /// selects the loader by its extension; the gate is the region's, the
    /// packet's `CanIssueEstateCommand(agentId, false)` at 11236 — the same one
    /// the download's arm runs, and `HandleUploadTerrain`
    /// (`EstateManagementModule.cs` 1826-1856) runs none of its own. One post, no
    /// answer: the pin's delegate returns nothing to the viewer, and the upload's
    /// alerts and `RequestXfer` come back on the viewer's feed.
    UploadTerrain(String),
    /// A viewer's `SoundTrigger`. `HandleSoundTrigger`
    /// (`LLClientView.cs` 9516–9525) reads the packet's `SoundID`, `Gain`,
    /// `Position` and `Handle`, and substitutes the circuit's own agent id for
    /// the owner, object and parent, so those three are not carried here. One
    /// post, no answer. A full inbound queue drops it.
    SoundTrigger {
        sound_id: Uuid,
        gain: f32,
        position: [f32; 3],
        handle: u64,
    },
    /// `RequestXfer` (Q735): the viewer asked for a registered Xfer file by
    /// name. `HandleRequestXfer` (`LLClientView.cs` 10348-10352) reads the
    /// id and the name through `Util.FieldToString`, and the burst the module
    /// sizes (`XferModule.cs` 269-273) reads this circuit's live task drip
    /// and ping — `GetAgentThrottleSilent(Task)` and `PingTimeMS`, which the
    /// frame thread cannot read — so both readings ride the post. One post,
    /// no answer: the chunks the request started come back on the viewer's
    /// feed as `AvatarPacket::Xfer`.
    XferRequest {
        xfer_id: u64,
        file_name: String,
        task_throttle: i64,
        ping_ms: i64,
    },
    /// `ConfirmXferPacket` (Q735): the viewer acked an Xfer packet.
    /// `HandleConfirmXferPacket` (10360-10364) reads the id and the packet
    /// number with its high bit still on; `XferDownLoad.AckPacket` (441)
    /// masks it. One post, no answer.
    XferConfirm { xfer_id: u64, packet: u32 },
    /// `AbortXfer` (Q735): the viewer ended an Xfer transfer.
    /// `HandleAbortXfer` (10366-10370) reads the id. One post, no answer.
    XferAbort { xfer_id: u64 },
    /// `RequestTaskInventory` (289, Q856, P5.103): the contents of one prim.
    /// `HandleRequestTaskInventory` (`LLClientView.cs` 10592-10596) casts the
    /// packet and invokes `OnRequestTaskInventory` with the client and
    /// `InventoryData.LocalID`, and reads nothing else of it. One post, and the
    /// answer is not a reply to this post: the region registers the prim's
    /// inventory file with the download machine and sends the viewer a
    /// `ReplyTaskInventory` naming it, which comes back on the feed as
    /// `AvatarPacket::ReplyTaskInventory`. The packet carries `AgentData`, so
    /// `valid_packet_ids` checked both ids above and the handler runs no gate of
    /// its own — the region's inventory-edit check sets the two figures the
    /// file's asset ids and its privileged mask are built from.
    RequestTaskInventory { local_id: u32 },
    /// `MoveTaskInventory` (288, Q915, P5.117): one item out of one prim's
    /// contents into the folder the viewer named. `HandleMoveTaskInventory`
    /// (`LLClientView.cs` 10643-10650) casts the packet and invokes
    /// `OnMoveTaskItem` with the client, `AgentData.FolderID`,
    /// `InventoryData.LocalID` and `InventoryData.ItemID`, and reads nothing
    /// else of it. One post, and the answer is not a reply to this post: the
    /// region gives the built copy to the inventory service and that add owes
    /// the mover an `UpdateCreateInventoryItem` whatever it answered
    /// (`Scene.Inventory.cs` 711-715), which comes back on the feed as
    /// `AvatarPacket::CreateUpdate`. As with 289 the packet carries `AgentData`,
    /// so `valid_packet_ids` checked both ids above and the handler runs no gate
    /// of its own; the one thing 288's layout has that 289's does not is
    /// `FolderID`, which travels inside `AgentData` and not in a block beside it.
    ///
    /// `generation` is not the packet's. It is the circuit's own identity — the
    /// generation this region's admission made for it, the same [`CircuitExpect`]
    /// field the estate delta carries — stamped here, before the post leaves the
    /// circuit, because the pin's handler is queued on the *receiving* client's
    /// own `JobEngine` (`LLClientView.cs` 786, one engine per view at 555) and a
    /// closed circuit's engine is stopped and its queue disposed (637,
    /// `JobEngine.cs` 123). The scene thread cannot recover that identity later:
    /// a receive loop that was told to stop can still handle one buffered
    /// datagram before it polls the stop again, so a drag posted after the seat
    /// changed would otherwise be attributed to the circuit that took the seat.
    /// The frame compares it against the generation it seated and refuses a drag
    /// from any other (Q915's design, points 1 and 3).
    MoveTaskInventory {
        local_id: u32,
        item_id: Uuid,
        folder_id: Uuid,
        generation: Uuid,
    },
    /// `TransferRequest` (153, Q939, P5.117): a viewer opened a notecard or a
    /// script and asked for the asset behind it.
    /// `HandleTransferRequest` (`LLClientView.cs` 10192-10221) branches on
    /// `TransferInfo.SourceType`, and the packet's four fields are all that
    /// reaches the region. One post, and the answer is not a reply to this post:
    /// the region runs the gate and sends the viewer a `TransferInfo` and one or
    /// more `TransferPacket`s, which come back on the feed as
    /// `AvatarPacket::TransferInfo` and `AvatarPacket::TransferPacket` — or
    /// nothing at all, since every refusal in
    /// `HandleSimInventoryTransferRequestWithPermsCheck` (10223-10332) is a bare
    /// `return`. The packet carries no `AgentData`, so `valid_packet_ids` above
    /// had nothing to check.
    TransferRequest {
        transfer_id: Uuid,
        channel_type: i32,
        source_type: i32,
        params: Vec<u8>,
    },
    /// `TransferAbort` (155, Q939): the packet `SendTransferAbort`
    /// (3318-3325) would build, which nothing in the tree builds.
    /// `HandleTransferAbort` (11586-11588) is registered at 8530 and empty, so
    /// this post carries the packet's two fields to a frame arm that answers
    /// nothing. One post, no answer.
    TransferAbort {
        transfer_id: Uuid,
        channel_type: i32,
    },
    /// `RemoveTaskInventory` (287, Q938): the viewer took an item out of one
    /// prim's contents, which the region gives to their Trash.
    /// `HandleRemoveTaskInventory` (`LLClientView.cs` 10637-10641) casts the
    /// packet and invokes `OnRemoveTaskItem` with the client,
    /// `InventoryData.ItemID` and `InventoryData.LocalID` — the two fields of
    /// the one block and nothing else — and reads no field of `AgentData`
    /// beyond the ids `valid_packet_ids` checked above. `Scene.cs` 3687 wires
    /// the event to `Scene.RemoveTaskInventory` (`Scene.Inventory.cs`
    /// 1899-1944), which resolves the prim, puts `CanEditObjectInventory`
    /// (`PermissionsModule.cs` 1390-1403) over it, finds the row, reads the
    /// agent's Trash folder and moves the row out; all four reads are store or
    /// service reads, so this post carries the agent the packet arrived on, the
    /// two ids and the circuit's own admission generation and nothing else.
    ///
    /// One post, and the answer is not a reply to this post: the move rides the
    /// inventory worker, whose add owes the remover an
    /// `UpdateCreateInventoryItem` (`Scene.Inventory.cs` 711-715 at 2067) and
    /// whose completion the frame applies to run the pin's 1931 re-check and
    /// 1943 `SendPropertiesToClient`. The only other thing a viewer can hear is
    /// the alert 1927 sends when the build refused.
    ///
    /// `generation` is the circuit's own identity, stamped here for the reason
    /// [`SceneCall::MoveTaskInventory`] gives: the pin queues this handler on
    /// the receiving client's `JobEngine` too (8612 beside 8613, one engine per
    /// view at 555), so a delete of a departing circuit and a delete of the
    /// seated one are different drags of the same row, and the frame needs the
    /// circuit's own identity to tell them apart and to re-run this circuit's
    /// own deferred deletes when the worker answers.
    RemoveTaskInventory {
        local_id: u32,
        item_id: Uuid,
        generation: Uuid,
    },
    /// `SendXferPacket` (Q738, P5.18g): one datagram of a terrain upload the
    /// viewer is sending. `HandleSendXferPacket` (`LLClientView.cs`
    /// 10354-10358) reads the id, the packet number with its last-packet bit
    /// still on, and `DataPacket.Data`, and raises `OnXferReceive` — which the
    /// region's upload subscribed and the download did not, so this post is the
    /// upload's and [`SceneCall::XferRequest`] above is the download's. The
    /// packet carries no `AgentData`, so no id check ran above; the client it arrived
    /// on rides `post_scene`, and the region answers it only for the upload's viewer.
    /// `data` is the payload as the circuit decoded it, at most the datagram bound
    /// the circuit already applied; the region's machine assembles the file from
    /// these and bounds the total itself. One post, no answer: the confirm, the
    /// abort or the completed file come back on the viewer's feed.
    XferUploadPacket {
        xfer_id: u64,
        packet: u32,
        data: Vec<u8>,
    },
    /// `EstateOwnerMessage` with the method `getinfo` (Q715,
    /// LLClientView.cs 11024–11029): the viewer opened the region's estate
    /// floater and asks for its detail. `invoice` is the packet's
    /// `MethodData.Invoice`, which the reply carries back unchanged. One post,
    /// no answer: the region gates it on `CanIssueEstateCommand` and the frame
    /// queues the `estateupdateinfo` packet and the four `setaccess` lists onto
    /// this viewer's own feed, so a refused post waits on nothing.
    EstateInfoRequest { invoice: Uuid },
    /// `EstateOwnerMessage` with the method `simulatormessage`
    /// (LLClientView.cs 11165–11174, Q664): the region's blue-box text,
    /// converted at the circuit. One post, no answer: the region gates it on
    /// `CanIssueEstateCommand` and its arm is `SendSimulatorBlueBoxMessage`
    /// (`EstateManagementModule.cs` 1618–1625), the dialog module's
    /// `SendNotificationToUsersInRegion` walk (`DialogModule.cs` 189–195) —
    /// the non-modal `AgentAlert` to every root client, the two from-fields
    /// dropped by the pin's method. A refused post waits on nothing, as the
    /// pin's silent return does.
    SimulatorBlueBox(crate::estate_owner_message::SimulatorBlueBoxMessage),
    /// `EstateOwnerMessage` with the method `instantmessage`
    /// (LLClientView.cs 11175–11201, Q664): the estate's blue-box text,
    /// converted at the circuit under the case's two forms. The region gates
    /// it on `CanIssueEstateCommand` and its arm is
    /// `SendEstateBlueBoxMessage` (`EstateManagementModule.cs` 1627–1631),
    /// which raises `OnEstateMessage` through `TriggerEstateMessage`
    /// (2407–2410); the in-process delivery is ferroan-region's Q663
    /// `on_estate_message` and the connector's post to the estate's other
    /// regions is P5.17c's. Unlike [`SceneCall::SimulatorBlueBox`], whose
    /// arm posts the frame walk and answers at once, this one is awaited on
    /// the circuit's task: the raise runs the handler's delivery, and
    /// `post_scene` would drop the answer's future before it ran, as
    /// [`SceneCall::SetRegionDebug`]'s is.
    EstateBlueBox(crate::estate_owner_message::EstateBlueBoxMessage),
    /// `EstateOwnerMessage` with the method `estatechangeinfo` (Q716,
    /// LLClientView.cs 11264–11271): the viewer's estate floater wrote the
    /// estate's flags. The two words of 11267–11268 are converted here, as
    /// every other (260) case's are, and the post carries the invoice the
    /// reply echoes. One post, no answer: the region gates it on
    /// `CanIssueEstateCommand` (11265) and the frame writes the nine settings,
    /// clears the parcel environments the override guard names and queues the
    /// one `estateupdateinfo` packet onto this viewer's own feed, so a refused
    /// post waits on nothing.
    EstateChangeInfo(crate::estate_owner_message::EstateChangeInfoMessage),
    /// `EstateOwnerMessage` with the method `telehub` (Q743,
    /// LLClientView.cs 11273–11288): the telehub floater's command. The word
    /// of parameter 0 and the guarded `param1` of 11280–11284 are converted
    /// here, as every other (260) case's are. One post, no answer: the region
    /// gates it on `CanIssueEstateCommand` (11274) and its arm is
    /// `HandleOnEstateManageTelehub` (`EstateManagementModule.cs`
    /// 1573–1616), which runs the command and then answers the one viewer with
    /// a `TelehubInfo` packet — `SendTelehubInfo` (2413–2443) over
    /// `LLClientView.SendTelehubInfo` (6727–6742), on the task category. A
    /// refused post waits on nothing, as [`SceneCall::EstateChangeInfo`]'s
    /// does not.
    Telehub(crate::estate_owner_message::TelehubMessage),
    /// `EstateOwnerMessage` with the method `restart` (Q726,
    /// LLClientView.cs 11126–11136): the viewer's estate floater asked the
    /// region to restart. Every parameter block the pin converts through
    /// `Utils.TryParseSingle` rides as one `i32` — the pin's
    /// `(int)timeSeconds` — in block order, and a packet whose blocks none
    /// convert posts the call with an empty vec, as the pin's `foreach` fires no
    /// event. One post, no answer: the region gates it on
    /// `CanIssueEstateCommand` (11127), and its arm is
    /// `HandleEstateRestartSimRequest` (`EstateManagementModule.cs`
    /// 758–785) — the disabled alert, the `-1` delay and the `ScheduleRestart`
    /// ladder — whose notices and countdown the region's restart worker drives,
    /// so the post answers at once and a refused post waits on nothing.
    EstateRestart(Vec<i32>),
    /// `EstateOwnerMessage` with the method `teleporthomeuser` (`kick: false`)
    /// or `kickestate` (`kick: true`) (Q726, LLClientView.cs 11216–11222 and
    /// 11319–11327): send one prey home, or kick it out. Both fire the pin's
    /// `OnEstateTeleportOneUserHomeRequest`; home reads `ParamList[1]` and kick
    /// reads `ParamList[0]`, and the region gates each on
    /// `CanIssueEstateCommand`. This one is awaited on the circuit's task, as
    /// [`SceneCall::EstateBlueBox`]'s is: the region's arm runs the
    /// `EstateModule` override (`EstateModule.cs` 239–279), which sends the prey
    /// home over the frame and the estate connector and, when the prey is not
    /// local, posts the connector's one-user home — a delivery `post_scene`
    /// would drop the answer's future before it ran.
    EstateTeleportHomeOne { prey: Uuid, kick: bool },
    /// `EstateOwnerMessage` with the method `teleporthomeallusers` (Q726,
    /// LLClientView.cs 11223–11228): send every root avatar of the estate's
    /// regions home. The pin reads no parameter block and fires
    /// `OnEstateTeleportAllUsersHomeRequest`; the region gates it on
    /// `CanIssueEstateCommand` and its arm runs the `EstateModule` override
    /// (`EstateModule.cs` 281–312), which walks this region's roots and posts
    /// the estate connector's all-users home to the estate's other regions.
    /// Awaited, as [`SceneCall::EstateTeleportHomeOne`]'s is.
    EstateTeleportHomeAll,
    /// `AvatarPickerRequest` (26, Q920 row P6.46): the viewer's people search.
    /// `HandleAvatarPickerRequest` (`LLClientView.cs` 9527-9537 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) casts the packet, reads
    /// `AgentData.AgentID`, `AgentData.QueryID` and `Utils.BytesToString(querydata.Name)`,
    /// and raises `OnAvatarPickerRequest`; `UserManagementModule` subscribes at
    /// 194 and answers at 240-247 with `GetUserData(query, 500, 1)` and
    /// `SendAvatarPickerReply`. The `AgentID` is this circuit's own and the
    /// `QueryID` rides the answer rather than the call, because the circuit does
    /// not hold the packet by the time the region answers — the reason
    /// [`GroupRequest::Profile`] carries its group.
    ///
    /// The query is the packet's text with one trailing NUL dropped and an
    /// embedded one kept ([`message_str`]), passed to the account service
    /// **raw**: `GetUserData` hands its `query` argument straight to
    /// `GetUserAccounts` (287) and trims nothing, and the lower-cased form the
    /// cache pass matches with (310) is the region's own. The two page arguments
    /// the pin passes — 500 and 1 — are never applied by `GetUserData` (276-323)
    /// and are not carried here.
    ///
    /// The answer is [`SceneReply::AvatarPicker`], and a region with no account
    /// service answers an empty list rather than [`SceneReply::Missing`],
    /// because the pin's guard (278-279) returns `new List<UserData>()` and
    /// `SendAvatarPickerReply` then sends a (28) whose count byte is zero
    /// (3106-3112).
    AvatarPicker { query: String },
    /// `ForceScriptControlRelease` (Q930, LLClientView.cs 8572 and
    /// 9614-9617): the viewer's "Release Keys" button. The pin's handler takes
    /// the packet as `_`, reads no field of it and acts on the client's own
    /// `m_agentId`, so the post carries the agent the circuit already
    /// authenticated and nothing else. The ids were checked like every other
    /// `AgentData`-bearing message: the template gives this one both of them and
    /// the pin registers it with id validation, so `valid_packet_ids` above
    /// dropped a mismatched packet.
    ///
    /// One post, no answer: the region's arm is the frame's
    /// `force_script_control_release`, which runs
    /// `ScenePresence.HandleForceReleaseControls` (6542-6576) — every
    /// registration dropped, one `ScriptControlChange` of `int.MaxValue` back to
    /// the viewer, the take-control bit off this presence's own script grants,
    /// and an avatar holding an object seat stood up — `IsSatOnObject` (1019)
    /// and not `IsSitting` (1020), so a ground sitter keeps its seat. A refused
    /// post waits on the circuit like the others, because the button is the
    /// viewer's only way to ask.
    ForceScriptControlRelease,
    /// The stored pose. A missing record is [`SceneReply::Missing`].
    Read,
    /// `RezScript` (304, Q897, P5.103a): the viewer put a script into an
    /// object's Contents — "New Script" in the Contents tab, or a script
    /// dragged onto an object. `HandleRezScript` (`LLClientView.cs`
    /// 10652-10686) compares the packet's `AgentData` with its own client and
    /// then copies nineteen fields of `InventoryBlock` onto an
    /// `InventoryItemBase`; [`ferroan_scene::rez_script::RezScriptJob`] carries
    /// the fifteen `Scene.RezScript` (`Scene.Inventory.cs` 2575-2585) and
    /// `RezNewScript` (2667-2742) read, the agent being the client the packet
    /// arrived on. The ids were compared before the handler ran: the template
    /// gives this message both of them (`RezScript`'s `ID_CHECK` at agent 0 and
    /// session 16) and it is registered with id validation (8615), so
    /// `valid_packet_ids` above dropped a mismatched packet and the pin's own
    /// 10659 test has already happened by the time this post is made. One post,
    /// no answer: the pin's `RezScript` returns void, and what the viewer sees
    /// is `SendPropertiesToClient` for the part the script landed on (2584),
    /// which the region puts on this client's feed.
    RezScript(ferroan_scene::rez_script::RezScriptJob),
}

/// One user of an (26) answer (Q920): `UserData`'s id and its two names, the
/// three fields `LLClientView.SendAvatarPickerReply` (3096-3160 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) writes into the (28). The other
/// four `GetUserData` copies onto a `UserData` — `HasGridUserTried`,
/// `IsUnknownUser`, `IsLocal`, `DisplayName` and `NameChanged` (293-299) — reach
/// no field of the reply and are not carried.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScenePickerUser {
    pub id: Uuid,
    pub first: String,
    pub last: String,
}

/// One `RezObject` from the agent's inventory, as `HandlerRezObject`
/// (`LLClientView.cs` 9197–9208) passes it to `Scene.RezObject`. The group
/// is the packet's; the frame zeroes it unless the agent is a member.
/// `RemoveItem` and the masks in `RezData` and `InventoryData` are not read by
/// the pin's rez.
#[derive(Clone, Debug, PartialEq)]
pub struct InventoryRez {
    pub item_id: Uuid,
    pub group: Uuid,
    pub ray_start: [f32; 3],
    pub ray_end: [f32; 3],
    pub ray_target: Uuid,
    pub ray_end_is_intersection: bool,
    pub rez_selected: bool,
}

/// One `ObjectAdd`. The frame places it and checks the parcel.
#[derive(Clone, Debug)]
pub struct AddedPrim {
    pub group: Uuid,
    pub pcode: u8,
    pub state: u8,
    pub path_curve: u8,
    pub profile_curve: u8,
    pub path_begin: u16,
    pub path_end: u16,
    pub path_scale_x: u8,
    pub path_scale_y: u8,
    pub path_shear_x: u8,
    pub path_shear_y: u8,
    pub path_twist: i8,
    pub path_twist_begin: i8,
    pub path_radius_offset: i8,
    pub path_taper_x: i8,
    pub path_taper_y: i8,
    pub path_revolutions: u8,
    pub path_skew: i8,
    pub profile_begin: u16,
    pub profile_end: u16,
    pub profile_hollow: u16,
    pub ray_start: [f32; 3],
    pub ray_end: [f32; 3],
    pub ray_target: Uuid,
    pub ray_end_is_intersection: u8,
    pub scale: [f32; 3],
    pub rotation: [f32; 4],
    pub add_flags: u32,
}

/// One `MultipleObjectUpdate` block. The frame decodes `kind` and `data`.
#[derive(Clone, Debug)]
pub struct ObjectEdit {
    pub local_id: u32,
    pub kind: u8,
    pub data: Vec<u8>,
}

/// One `SurfaceInfo` block of a grab packet (Q837): the face the viewer
/// touched and its surface data, in the wire's own field names. The pin's
/// adapters convert every block 1:1 (`LLClientView.cs` 9890–9971) and the
/// region's handlers take the first block only
/// (`Scene.PacketHandlers.cs` 328–330's `surfaceArg = surfaceArgs[0]`); the
/// frame builds the detect record's face, texture point, surface point,
/// normal and binormal from it, and an absent block leaves the record's
/// invalid defaults (`Helpers.cs` 156–164's
/// `initializeSurfaceTouch`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ObjectSurface {
    pub uv_coord: [f32; 3],
    pub st_coord: [f32; 3],
    pub face_index: i32,
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub binormal: [f32; 3],
}

/// One generated `SurfaceInfo` block's six fields as the wire carries them,
/// in the shape the frame reads (Q837). The three grab packets each generate
/// their own block type with the same six fields, so the conversion is one
/// function over the fields rather than one over the type.
fn object_surface(
    uv_coord: glam::Vec3,
    st_coord: glam::Vec3,
    face_index: i32,
    position: glam::Vec3,
    normal: glam::Vec3,
    binormal: glam::Vec3,
) -> ObjectSurface {
    ObjectSurface {
        uv_coord: [uv_coord.x, uv_coord.y, uv_coord.z],
        st_coord: [st_coord.x, st_coord.y, st_coord.z],
        face_index,
        position: [position.x, position.y, position.z],
        normal: [normal.x, normal.y, normal.z],
        binormal: [binormal.x, binormal.y, binormal.z],
    }
}

/// The eighteen `ObjectShape` fields. The frame copies them onto the part.
#[derive(Clone, Copy, Debug)]
pub struct ShapeUpdate {
    pub path_begin: u16,
    pub path_end: u16,
    pub path_scale_x: u8,
    pub path_scale_y: u8,
    pub path_shear_x: u8,
    pub path_shear_y: u8,
    pub path_skew: i8,
    pub profile_begin: u16,
    pub profile_end: u16,
    pub path_curve: u8,
    pub profile_curve: u8,
    pub profile_hollow: u16,
    pub path_radius_offset: i8,
    pub path_revolutions: u8,
    pub path_taper_x: i8,
    pub path_taper_y: i8,
    pub path_twist: i8,
    pub path_twist_begin: i8,
}

/// One appearance block. The frame applies the edit check and the part update.
#[derive(Clone, Debug)]
pub enum AppearanceUpdate {
    Texture {
        local_id: u32,
        bytes: Vec<u8>,
    },
    Shape {
        local_id: u32,
        fields: ShapeUpdate,
    },
    Extra {
        local_id: u32,
        kind: u16,
        in_use: bool,
        data: Vec<u8>,
    },
    Click {
        local_id: u32,
        action: u8,
    },
    Material {
        local_id: u32,
        material: u8,
    },
}

/// One `ObjectFlagUpdate`. `casts_shadows` is not used.
#[derive(Clone, Debug)]
pub struct FlagUpdate {
    pub local_id: u32,
    pub use_physics: bool,
    pub temporary: bool,
    pub phantom: bool,
    /// Absent when the packet has no extra-physics block. That is `PhysShapeType.invalid`.
    pub extra: Option<ExtraPhysicsUpdate>,
}

/// The first `ExtraPhysics` block.
#[derive(Clone, Copy, Debug)]
pub struct ExtraPhysicsUpdate {
    pub shape_type: u8,
    pub density: f32,
    pub friction: f32,
    pub restitution: f32,
    pub gravity_multiplier: f32,
}

/// One `ObjectPermissions` block. The frame decides god and whether the edit is allowed.
#[derive(Clone, Copy, Debug)]
pub struct PermissionUpdate {
    pub local_id: u32,
    pub field: u8,
    pub set: u8,
    pub mask: u32,
}

/// Bounds from `ParcelPropertiesRequest`. `MathF.Round` happens on the frame.
#[derive(Clone, Copy, Debug)]
pub struct ParcelQuery {
    pub west: f32,
    pub south: f32,
    pub east: f32,
    pub north: f32,
    pub sequence_id: i32,
    pub snap_selection: bool,
}

/// The departing avatar for a source hop.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneDeparture {
    pub flying: bool,
    pub pose: HopPose,
    /// The attachments worn at departure (`CopyAttachments` 315), carried
    /// out as the returning `UpdateAgent`'s `attach_objects`.
    pub attachments: Vec<CrossAttachment>,
}

/// The agent's active group as `GroupsModule.SendDataUpdate` copies it for
/// packet 387. The packet carries no session id; an absent membership leaves
/// every field at its default.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneAgentData {
    pub first_name: String,
    pub last_name: String,
    pub group_title: String,
    pub group_name: String,
    pub active_group_id: Uuid,
    pub group_powers: u64,
}

/// One row of the membership list `GroupsModule.GetProfileListedGroupMemberships`
/// (`Addons/OpenSim.Addons.Groups/GroupsModule.cs` 1564-1605) answers and
/// `LLClientView.SendAgentGroupDataUpdate` (4216-4247) puts on the wire — as the
/// `AgentGroupDataUpdate` event while the viewing agent's caps event queue is
/// open (4221-4225), and as packet 389 when it is not (4228-4246): the six
/// fields of the packet's `GroupData` block, plus `ListInProfile`, which the
/// event's `NewGroupData` list carries beside them
/// (`EventQueueGetHandlers.cs` 307-349) and the UDP packet does not.
///
/// `group_title` is the seventh field and the one Q921 adds: the (173)
/// `AvatarGroupsReply` event writes it as `GroupTitle`
/// (`LLClientView.cs` 4201), the 389 and the `AgentGroupDataUpdate` event have no
/// element for it, and the connector's own row already carries it
/// (`MembershipRecord.group_title`, empty when the selected role is not among the
/// group's roles). It rides the row rather than a type of its own because the
/// (169) resident answer carries the whole list and a second list type would be a
/// second thing to keep in step.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneGroupMembership {
    pub group_id: Uuid,
    pub group_name: String,
    pub group_powers: u64,
    pub accept_notices: bool,
    pub group_insignia_id: Uuid,
    pub contribution: i32,
    pub list_in_profile: bool,
    pub group_title: String,
}

/// One row of `GroupsModule.GroupMembersRequest`'s answer (828-845), the six
/// fields `LLClientView.HandleGroupMembersRequest` (11975-11980) copies into one
/// `GroupMembersReplyPacket.MemberData` block (Q762). `ListInProfile` and
/// `AcceptNotices` are on `GroupMembersData` (`GroupData.cs` 107-108) and the
/// block has no room for either, so they do not ride here.
///
/// `title` and `online_status` are `String` and not `Option<String>`: the pin
/// writes `m.Title == null ? [] : Util.StringToBytes256(m.Title)` (11979) and
/// `Util.StringToBytes256(m.OnlineStatus)` (11977), and the two spellings the
/// service produces for a missing value — a null `Title` and the empty string —
/// reach the same bytes, the empty array, which
/// `fixtures/alert-bytes/str2bytes.txt` records for `Utils.StringToBytes` and
/// which the oracle's `null-title-and-status` and `empty-title-and-status` cases
/// record again for this packet. `online_status` really is null on the pin's own
/// path: `GroupsService.GetGroupMembers` (302-380) writes `"Online"`, `"unknown"`
/// or a date only inside `if (gridUsers.TryGetValue(...))` (359-371), so a member
/// with no grid-user row keeps the struct's null (103). Ferroan's service folds
/// that null to the empty text at its own boundary and the bytes agree.
///
/// `agent_id` is the uuid, not the service's text. The pin's row is a `UUID`
/// (`GroupData.cs` 101) because both connectors narrow the stored principal
/// through `ForeignImporter.ConvertGroupMembersData` (40-57), which calls
/// `Util.ParseUniversalUserIdentifier` (`Util.cs` 3928-4009) and keeps only its
/// uuid, before the region sees it. That narrowing never drops a row: a text it
/// refuses answers `UUID.Zero` — 3965-3972 writes the nil and not the id the
/// text's head carries — and the member still appears. The region does the same
/// narrowing with `ferroan_region::groups::member_agent_id` and answers the nil
/// for a row it refuses, so a member is never lost between the service and the
/// packet and `GroupData.MemberCount` (11967) never over-counts the rows the
/// blocks carry. `docs/found/Q762.md` records the text shape the two uuid rules
/// of the store read differently.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneGroupMember {
    pub agent_id: Uuid,
    pub contribution: i32,
    pub online_status: String,
    pub agent_powers: u64,
    pub title: String,
    pub is_owner: bool,
}

/// One row of `GroupsModule.GroupTitlesRequest`'s answer (804-826): the title
/// of one role the requesting avatar holds in the group, and whether that role
/// is the group's selected one. A non-member holds no role and so answers an
/// empty list, which `LLClientView.HandleGroupTitlesRequest` (11846-11876)
/// still replies to with no `GroupData` block.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneGroupTitle {
    pub title: String,
    pub role_id: Uuid,
    pub selected: bool,
}

/// One row of `GroupsModule.GroupNoticesListRequest`'s answer (1024-1039): the
/// six fields `GroupsExtendedData.ExtendedGroupNoticeData.ToGroupNoticeData()`
/// (`GroupsExtendedData.cs` 87-98) copies out of a stored notice, in the order
/// `LLClientView.HandleGroupNoticesListRequest` (12152-12165) writes them into
/// the (59) one `DataBlock` per row.
///
/// The row carries no group id and no request id, because the (59) echoes both
/// from its own `AgentData` and the circuit keeps them. `Message` is not here:
/// the list answer never carries it, and only `CreateGroupNoticeIM` (1177) joins
/// it to the subject with a `|`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneGroupNotice {
    /// `NoticeData.NoticeID`, and the id a following (60) asks for.
    pub notice_id: Uuid,
    /// `NoticeData.TMStamp`, the stored wall-clock second
    /// (`GroupsService.cs` 1148).
    pub timestamp: u32,
    /// `NoticeData.FromName`, the sender's name as the notice was stored.
    pub from_name: String,
    /// `NoticeData.Subject`, the text before the first `|` of the posted body.
    pub subject: String,
    /// `NoticeData.HasAttachment`. The attachment's own item id and owner id
    /// are stored (`GroupsService.cs` 1198-1216) and never reach the (59).
    pub has_attachment: bool,
    /// `NoticeData.AttachmentType`, which the (59) names `AssetType`.
    pub asset_type: u8,
}

/// `GroupsModule.GroupProfileRequest`'s answer (891-924): the sixteen fields
/// `LLClientView.HandleGroupProfileRequest` (11881-11939) copies into packet
/// 352's `GroupData` block, each string cut to the pin's own length. A group
/// with no row never reaches this type: the region answers
/// [`SceneReply::Missing`], which is the pin's `d.GroupID.IsZero()` test
/// (11903-11904) reached from the side that holds the record.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneGroupProfile {
    pub group_id: Uuid,
    pub name: String,
    pub charter: String,
    pub show_in_list: bool,
    pub member_title: String,
    pub powers_mask: u64,
    pub insignia_id: Uuid,
    pub founder_id: Uuid,
    pub membership_fee: i32,
    pub open_enrollment: bool,
    pub money: i32,
    pub membership_count: i32,
    pub roles_count: i32,
    pub allow_publish: bool,
    pub mature_publish: bool,
    pub owner_role: Uuid,
}

/// `GroupsModule.SendAgentGroupDataUpdate(remoteClient, true)`'s whole answer
/// to one activate (1537-1556): the 387 `SendDataUpdate` builds (1608-1650),
/// the title `SendScenePresenceUpdate` (1507-1527) stores and broadcasts, and
/// the membership rows that follow. `title` is the active group's title as the
/// service read it — empty for a zero group or one the agent does not belong
/// to — and the circuit posts it to the frame between the two sends, which is
/// where the pin runs it.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneGroupUpdate {
    pub agent_data: SceneAgentData,
    pub title: String,
    pub memberships: Vec<SceneGroupMembership>,
}

/// The seven fields past the one each `GroupData` block has alone: the (339)
/// carries `Name` and the (341) carries `GroupID`, and
/// `Charter`, `ShowInList`, `InsigniaID`, `MembershipFee`, `OpenEnrollment`,
/// `AllowPublish` and `MaturePublish` ride both in the same order, declared
/// once in `message_template.msg` under each packet.
///
/// The charter is `Utils.BytesToString`'s read of the `Variable 2` field
/// (libopenmetaverse `OpenMetaverse.Types/UtilsConversions.cs` 1894-1902 at
/// `a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b`) — one trailing NUL dropped,
/// everything before it kept, an embedded NUL and the bytes after it kept —
/// which is `ferroan_protocol::bytes_to_string`, not
/// `ferroan_protocol::field_str`, which cuts at the first NUL. The two differ
/// on `"a\0bc"`: the first reads `a\0bc` and the second reads `a`, and the
/// pin's handlers read the first.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneGroupSettings {
    pub charter: String,
    pub show_in_list: bool,
    pub insignia_id: Uuid,
    pub membership_fee: i32,
    pub open_enrollment: bool,
    pub allow_publish: bool,
    pub mature_publish: bool,
}

/// `GroupsModule.CreateGroup` (968-1022 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) answered: the (340)
/// `SendCreateGroupReply` (`LLClientView.cs` 4469-4481) builds, and **only**
/// the (340).
///
/// `group_id` is the id the service returned, which the pin passes to
/// `SendCreateGroupReply` unchanged: zero on every refusal, because the
/// module's duplicate-name and create-level checks (972-990) answer before the
/// service is called and the service's own failure answers `UUID.Zero` with its
/// reason.
///
/// The founder's group data is **not** here. Q759's second FIX found this
/// variant carrying the whole [`SceneGroupUpdate`] beside the reply, which made
/// one answer wait for three reads the pin does not wait for: 1013 sends the
/// (340), then 1016's `SendAgentGroupDataUpdate` reaches 1640-1649 for the 387
/// and the title and only then 1552 for the membership rows. A viewer therefore
/// got its group id only after an account lookup that has nothing to do with
/// the create, and a failure of the last of the three reads threw away the
/// other two. The data now leaves as the two later parts of
/// [`SceneAnswer::Parts`], each sent when it is there, and a read that fails
/// loses its own part and no other.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneGroupReply {
    pub group_id: Uuid,
    pub success: bool,
    pub message: String,
}

/// `PresenceModule.OnRequestOnlineNotification` (116-146 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) answered: the two lists the
/// handler builds and hands to `SendAgentOnline` (3446-3462) and
/// `SendAgentOffline` (3464-3478).
///
/// `online` is the presence service's own echo — one entry per distinct
/// `PresenceInfo.UserID` it returned, in the order it returned them — and
/// `offline` is every requested id the service did not report, in request order
/// and de-duplicated, which is the pin's second `foreach` (135-140). Both lists
/// empty posts nothing, as the pin's two `if (…Count > 0)` guards do.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScenePresenceNotifications {
    pub online: Vec<Uuid>,
    pub offline: Vec<Uuid>,
}

/// One pick record as `UserProfileModule.PickInfoRequest` (`UserProfileModule.cs`
/// 1122-1124 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) hands
/// `LLClientView.SendPickInfoReply` (4520-4544): the thirteen arguments in the
/// order the pin passes them. `global_pos` is the parsed `Vector3d` of the
/// record's `GlobalPos` text, which [`crate::global_pos::parse_global_pos`] reads
/// with the pinned grammar and which the handler refuses the request on when it
/// does not parse (1068-1069), so it never reaches here unparsed.
#[derive(Clone, Debug, PartialEq)]
pub struct ScenePickInfo {
    pub pick_id: Uuid,
    pub creator_id: Uuid,
    pub top_pick: bool,
    pub parcel_id: Uuid,
    pub name: String,
    pub description: String,
    pub snapshot_id: Uuid,
    pub user: String,
    pub original_name: String,
    pub sim_name: String,
    pub global_pos: [f64; 3],
    pub sort_order: i32,
    pub enabled: bool,
}

/// One classified's details as `UserProfileModule.ClassifiedInfoRequest`
/// (`UserProfileModule.cs` 609-686 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) hands
/// `LLClientView.SendClassifiedInfoReply` (4314-4345): the fifteen arguments in
/// the order the pin passes them, and the fifteen fields of
/// [`ferroan_services::profiles::UserClassifiedAdd`] (`UserProfiles.cs` 33-49)
/// that they come from — the record the module reads at 637 off the cache or the
/// service replaces at 663.
///
/// Five of them are `int` at the pin and are cast `(uint)` at both call sites,
/// 642 and 683, so they are held as [`i32`] here and cast where the pin casts:
/// [`crate::State::send_classified_info_reply`]. The cast is the pin's unchecked
/// `int` to `uint`, so a negative `CreationDate` wraps to the same large `u32`
/// here as there and the wire is identical either way.
///
/// `global_pos` is the **only** field whose type the two sides disagree on, and
/// the disagreement is the pin's own. The model holds it as text
/// (`GlobalPos`, `"<0,0,0>"` by default) and the module parses it twice over:
/// `Vector3.TryParse` at 638 and 681 — OpenMetaverse's `Single` components — and
/// then `new Vector3d(globalPos)` at 4338, which widens each `float` to a
/// `double`. That is **not** `ferroan_region::global_pos::parse_global_pos`, which
/// reproduces `Vector3d.TryParse` and belongs to the (184)'s route; the two
/// part company on precision past 2^24, on overflow to infinity and on
/// underflow to zero, and `ferroan_region::global_pos::parse_global_pos_single`
/// is the second parse, which this row adds. The pin's `if(Vector3.TryParse(...))` guards both sends (638
/// and 681), so a record whose text does not parse answers **nothing** and
/// reaches neither the cache write at 676 nor the packet.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneClassifiedInfo {
    pub classified_id: Uuid,
    pub creator_id: Uuid,
    pub creation_date: i32,
    pub expiration_date: i32,
    pub category: i32,
    pub name: String,
    pub description: String,
    pub parcel_id: Uuid,
    pub parent_estate: i32,
    pub snapshot_id: Uuid,
    pub sim_name: String,
    pub global_pos: [f64; 3],
    pub parcel_name: String,
    /// `ad.Flags`, the model's own `byte`. `SendClassifiedInfoReply` raises it
    /// before it writes (4317-4319): `(classifiedFlags & 0x4e) == 0` adds `0x4`,
    /// the pin's "if none" test for any maturity bit, and the service's own
    /// handler answers the same rule (`crates/ferroan-services/src/profiles/
    /// handlers.rs` 307-310), so a record that came from the service usually
    /// already carries it. The rule is applied in the sender and not here
    /// because both of the module's sends go through that one sender.
    pub classified_flags: u8,
    pub price: i32,
}

/// `AvatarNotesUpdate` (177) as `LLClientView.HandleAvatarNotesUpdate`
/// (`LLClientView.cs` 12408-12414 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`)
/// hands `OnAvatarNotesUpdate`: the packet's `Data.TargetID` and its `Notes`
/// field through `Utils.BytesToString`. The author is **not** here, because the
/// pin does not take it from the packet — `UserProfileModule.NotesUpdate` (1454)
/// writes `UserId = remoteClient.AgentId`, the circuit's own agent, and the
/// packet's `AgentData.AgentID` never reaches the module.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneAvatarNotes {
    pub target: Uuid,
    pub notes: String,
}

/// `UpdateUserInfo` (401) as `LLClientView.HandleUpdateUserInfo`
/// (`LLClientView.cs` 9556-9568) hands `OnUpdateUserInfo`: `IMViaEMail` straight
/// from the packet and `DirectoryVisibility` through `Utils.BytesToString`,
/// compared with the literal `"hidden"` (9564) — any other text is visible, so
/// the pair is a bool and not the packet's own string. The subject is again the
/// circuit's agent (`UserProfileModule.cs` 1491) and not the packet's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneUserInfo {
    pub im_via_email: bool,
    pub visible: bool,
}

/// `AvatarPropertiesUpdate` (174) as `LLClientView.HandlerAvatarPropertiesUpdate`
/// (`LLClientView.cs` 9086-9105 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) hands
/// `OnUpdateAvatarProperties`: the packet's `PropertiesData` copied into a fresh
/// `UserProfileProperties` at 9093-9103, which is exactly these seven fields.
///
/// The subject is **not** here, for the reason the three above carry: the pin's
/// module writes `UserId = remoteClient.AgentId` (`UserProfileModule.cs` 1760)
/// and never reads the packet's `AgentData.AgentID`, so the region supplies it
/// from the circuit it arrived on. The three texts arrive through
/// [`message_str`] already converted, as the pin converts them in the client
/// stack, and the packet's own `AgentData.SessionID` (9090-9092 casts the whole
/// packet) is read by no one.
///
/// The pin's handler tests `c.OnUpdateAvatarProperties` for null first (9088)
/// and returns, and Ferroan's `registered()` test on the region side is the
/// same statement: an unsubscribed region answers a (174) with nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneAvatarPropertiesUpdate {
    pub image_id: Uuid,
    pub first_life_image_id: Uuid,
    pub about_text: String,
    pub first_life_text: String,
    pub publish_profile: bool,
    pub publish_mature: bool,
    pub web_url: String,
}

/// One resident's profile as `UserProfileModule.ProcessRequest` (104-220) assembles
/// it and the three senders take it (Q921).
///
/// The twenty fields are the whole of what `ProcessRequest` hands on: the ten of
/// `LLClientView.SendAvatarProperties` (3380-3397) less the two ids the circuit
/// writes itself, the five of `SendAvatarInterestsReply` (13422-13436) less its
/// `avatarID`, and the membership list `SendAvatarGroupsReply` (4176-4214) takes.
/// `agent` is the asked-about avatar and is carried because the three writers put
/// it in the reply's own `AgentData.AvatarID` rather than echoing the requester's,
/// for the reason [`SceneReply::NpcProfile`]'s `target` is carried.
///
/// Every string here is outside input — the profile service's row and the account
/// service's — and the four the pin's own sender does not cut are cut and reported
/// by the circuit that writes them, under `client.profile-text-bytes`
/// ([docs/limits/client.profile-text-bytes.md](../../../docs/limits/client.profile-text-bytes.md)).
/// The other four go through the two `StringToBytes` widths the pin passes and the
/// cut is the pin's. `membership_type` is the one field that reaches the packet as
/// a byte array rather than a text (`SendAvatarProperties`'s `Byte[] membershipType`,
/// 3380): `ProcessRequest` 122-138 builds it from the account's `UserTitle` through
/// the uncapped one-argument `Utils.StringToBytes`, or from a single flag byte when
/// the title is empty, and the pin cuts neither.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneAvatarProfile {
    pub agent: Uuid,
    pub about: String,
    pub born: String,
    pub membership_type: Vec<u8>,
    pub first_life_text: String,
    pub flags: u32,
    pub first_life_image: Uuid,
    pub image: Uuid,
    pub profile_url: String,
    pub partner_id: Uuid,
    pub want_to_mask: u32,
    pub want_to_text: String,
    pub skills_mask: u32,
    pub skills_text: String,
    pub language: String,
    /// `ProcessRequest` 152-155's `agentGroups`, and null on the wire's terms
    /// whenever the groups module is not held or the profile call did not answer:
    /// `None` sends no (173) at all (186, 198, 210 and 1679), and an empty list
    /// sends one with an empty `GroupData` array (4192-4193).
    pub groups: Option<Vec<SceneGroupMembership>>,
}

/// The frame's answer. A landing or a hop completion comes back as [`SceneReply::Pose`].
#[derive(Clone, Debug)]
pub enum SceneReply {
    Pose(LoginPose),
    Places(HashMap<Uuid, [f32; 3]>),
    Moved(SceneMove),
    Departure(SceneDeparture),
    /// The frame has no record for this agent. Not a refusal.
    Missing,
    /// A post with no answer was queued. No packet uses it.
    Applied,
    /// `UserProfileModule.UserPreferencesRequest` (1515-1533) answered: the
    /// asker's own three preferences, for packet 400. `SendUserInfoReply`
    /// (4453-4468) derives `DirectoryVisibility` from `visible` as the literal
    /// `"default"` or `"hidden"` and takes the `AgentID` from the circuit, so
    /// nothing else rides this.
    UserInfo {
        im_via_email: bool,
        visible: bool,
        email: String,
    },
    /// The agent's active group, ready for packet 387.
    AgentDataUpdate(SceneAgentData),
    /// `GroupsModule.ActivateGroup` (788-799) answered: the 387 for the viewer
    /// and the membership rows that follow it (Q758).
    GroupUpdate(SceneGroupUpdate),
    /// `GroupsModule.CreateGroup` (968-1022) answered: the (340) for the
    /// viewer, and nothing else (Q759). The founder's group data is the two
    /// parts below, which one request answers with through
    /// [`SceneAnswer::Parts`].
    CreateGroup(SceneGroupReply),
    /// The second of a create that took's three points, `SendDataUpdate`
    /// (1608-1650) at 1640-1649: the (387) and the title the circuit posts to
    /// the frame between the 387 and the rows. It is a part of its own because
    /// the pin reaches it before it reads the membership list, so a failure of
    /// that read loses the rows and not this (Q759).
    CreateGroupAgentData(SceneAgentData, String),
    /// The third of a create that took's three points: the membership rows
    /// `SendAgentGroupDataUpdate` (1552-1555) answers from
    /// `GetProfileListedGroupMemberships`. The pin reaches them last, and a
    /// read that fails sends nothing here rather than an empty list, which is
    /// why this is a part of its own and not a field of
    /// [`SceneReply::CreateGroupAgentData`]'s payload (Q759).
    CreateGroupMemberships(Vec<SceneGroupMembership>),
    /// `GroupsModule.UpdateGroupInfo` (949-958) answered on a false return:
    /// the text `SendAgentAlertMessage` raises, which is empty because neither
    /// connector ever assigns the out `reason`
    /// (`GroupsServiceRemoteConnectorModule.cs` 171-179). An update that took
    /// answers [`SceneReply::Applied`] and sends nothing.
    UpdateGroup(String),
    /// `GroupsModule.HandleUUIDGroupNameRequest` (323-340) answered: one name
    /// per id the request asked for, in the packet's own order, a group with no
    /// row answering `Unknown` as the pin's does.
    GroupNames(Vec<(Uuid, String)>),
    /// `GroupsModule.GroupMembersRequest` (828-845) answered (Q762): the whole
    /// member list of the group, in the service's own order, for the circuit to
    /// cut into blocks of 25. An empty list answers an empty list and not
    /// [`SceneReply::Missing`], because the pin's `while (indx < memberCount)`
    /// (11952) sends no packet for it while a non-empty list always sends at
    /// least one: the two are told apart by the list's length and not by the
    /// answer's variant.
    GroupMembers(Vec<SceneGroupMember>),
    /// `GroupsModule.GroupTitlesRequest` (804-826) answered: the titles the
    /// requesting avatar holds in the group, in the service's own order.
    GroupTitles(Vec<SceneGroupTitle>),
    /// `GroupsModule.GroupProfileRequest` (891-924) answered. A group with no
    /// row answers [`SceneReply::Missing`] instead, which is the pin's "don't
    /// send broken data" case (11903-11904) reached from the region, and sends
    /// nothing.
    GroupProfile(SceneGroupProfile),
    /// `GroupsModule.GroupNoticesListRequest` (1024-1039) answered: the rows the
    /// (59) carries, in the order `GetGroupNotices` returned them. The pin sorts
    /// nothing and caps nothing here; the cap is the region's own read, whose
    /// bound is `groups.notice-list-rows`. A group with no notices answers the
    /// empty list, which is the pin's `new DataBlock[0]` at 12150 reached with
    /// `gn.Length` zero, and a region with no groups module answers
    /// [`SceneReply::Missing`] and sends nothing (12137-12138).
    GroupNotices(Vec<SceneGroupNotice>),
    /// `PresenceModule.OnRequestOnlineNotification` (116-146) answered (Q862):
    /// the (322) and (323) rows. A region with no presence service answers
    /// [`SceneReply::Missing`] instead, which is the pin's null
    /// `IPresenceService` reaching `HandleGenericMessage`'s catch and sending
    /// nothing.
    PresenceNotifications(ScenePresenceNotifications),
    /// `UserProfileModule.ClassifiedsRequest` (`UserProfileModule.cs` 500-607)
    /// answered: the avatar the request asked about and its classifieds in the
    /// dictionary's own insertion order, which is the order the (42) blocks go
    /// out in (`LLClientView.cs` 4411-4435 walks `classifieds` with `foreach`).
    /// An unparseable or zero argument answers [`SceneReply::Missing`] and sends
    /// nothing (507-508); every failure past that — the module's own
    /// `m_MrOpenSimID` and NPC tests, a blank service URI, a call that answered
    /// `false`, a `result` that is not an array — answers an **empty** list, which
    /// is the pin's `SendAvatarClassifiedReply(targetID, classifieds)` on the
    /// dictionary it built and never filled.
    Classifieds {
        target: Uuid,
        classifieds: Vec<(Uuid, String)>,
    },
    /// `UserProfileModule.PicksRequest` (876-956) answered, on the same shape as
    /// [`SceneReply::Classifieds`] and with the same three ways to reach it. The
    /// rows are in the dictionary's insertion order and **not** sorted: the sort,
    /// the twenty-pick cut and the per-pick name width are
    /// `LLClientView.SendAvatarPicksReply`'s own (4374-4409), which is the client
    /// stack's and not the module's, so the circuit does them.
    Picks {
        target: Uuid,
        picks: Vec<(Uuid, String)>,
    },
    /// `UserProfileModule.NotesRequest` (1399-1426) answered: the avatar the
    /// request asked about and its notes. `None` is the pin's null `Notes`, which
    /// `Utils.StringToBytes(null, 1022)` writes as no bytes at all, and every
    /// failure past an unparseable argument — a blank service URI and a call that
    /// answered `false` — carries the `None` the model was built with, so the
    /// (176) still goes out with an empty notes field.
    Notes {
        target: Uuid,
        notes: Option<String>,
    },
    /// `UserProfileModule.PickInfoRequest` (1021-1125) answered. An unparseable
    /// argument, a blank service URI and a position that does not parse all
    /// answer [`SceneReply::Missing`] and send nothing; only a call that
    /// answered `false` differs from the three list methods, and it raises an
    /// alert rather than a reply (1061), which Q860's answer could not carry —
    /// [docs/found/Q860.md](../../../docs/found/Q860.md) records it.
    PickInfo(ScenePickInfo),
    /// `UserProfileModule.ClassifiedInfoRequest` (609-686) answered (Q921): one
    /// classified's fifteen cells, position already parsed by the second
    /// `ferroan_region::global_pos::parse_global_pos_single` route.
    ///
    /// [`SceneReply::Missing`] is every way the pin answers nothing, and there
    /// are three: the cache hit whose record's `GlobalPos` does not parse (638's
    /// `if` falls through to the unconditional `return` at 645), a blank service
    /// URI (651-654), and past the service a reply whose `CreatorId` is the zero
    /// UUID (665-666). The service's `false` return differs from all three and
    /// from the list methods', and it raises an alert — 659-660's
    /// `"Error getting classified info"`, non-modal — so it is
    /// [`SceneReply::Alert`] and not [`SceneReply::Missing`], which is
    /// [`SceneReply::PickInfo`]'s shape at 1061-1063 and not
    /// [`SceneReply::Classifieds`]'s.
    ///
    /// Boxed for the reason [`SceneReply::AvatarProfile`] gives: this variant is
    /// the second widest in the enum and [`SceneAnswer::Ready`] carries it whole.
    ClassifiedInfo(Box<SceneClassifiedInfo>),
    /// `LLClientView.SendAgentAlertMessage` (3232-3244): one alert packet, the
    /// text the region raised and whether it is modal. Q861's four profile
    /// writes raise one from three sources and no packet at all when the call
    /// lands — the service's `false` return (`UserProfileModule.cs`
    /// 1466-1467, 846-847, 1364-1365 and 1504) and two guards that are not on a
    /// `false` return, the note write's root-NPC test at 1445-1450 whose alert
    /// is 1448 and the classified delete's foreign branch at 834-838 whose alert
    /// is 836. Those six alerts pass false at five and true at 836, so this is
    /// the whole of three of their answers and the first half of the fourth's.
    /// It carries the text and not a packet, because the "/" a non-modal message
    /// gets, the receiving viewer's agent id and the 255-byte field are all the
    /// client stack's ([`crate::entity_feed::agent_alert`]), and the region holds
    /// none of the three.
    Alert {
        message: String,
        modal: bool,
    },
    /// `UserProfileModule.RequestAvatarProperties`'s NPC arm (1647-1655)
    /// answered (Q885, row P5.47d): the three `INPC` fields the arm reads off the
    /// presence it found, and the id it asked about.
    ///
    /// [`SceneReply::Missing`] is every id the arm does not answer here — a real
    /// user, a child presence, a bot this region no longer holds — which is the
    /// pin's fall-through past 1655 to the profile-service cache and the
    /// `AsyncPropsRequest` (1657 onward), and Ferroan's nothing on this route.
    /// Main answers the (169) for no id at all before this row, so every case that
    /// is not a root bot keeps sending nothing and this variant is the only new
    /// packet on the request.
    ///
    /// The eleven arguments the arm passes beside these three are literals of the
    /// arm and not of the bot, and they are not carried here: they live with the two
    /// packets in `circuit_avatar_properties`. `target` is carried because
    /// `SendAvatarProperties` writes it to the reply's own `AgentData.AvatarID`
    /// (`LLClientView.cs` 3386) rather than echoing the requester's, and the
    /// circuit does not hold the packet it was asked from by the time the frame
    /// answers.
    NpcProfile {
        target: Uuid,
        about: String,
        born: String,
        image: Uuid,
    },
    /// `UserProfileModule.RequestAvatarProperties`'s resident route (1657-1740)
    /// answered (Q921): the cache miss the worker filled, and the three sends it
    /// raises in the pin's order with the list the (173) event carries.
    ///
    /// This is the arm the pin reaches past 1655 — a real user, a child presence,
    /// or an id this region holds no NPC for. `ProcessRequest` writes them to the
    /// asker and to every other client waiting on the same avatar (183-215); the
    /// asker's three come back here, and the others' go out through the region's
    /// own door, which `docs/found/Q921.md` records.
    ///
    /// Boxed because this variant is 296 bytes and [`SceneAnswer::Ready`] carries
    /// it whole: unboxed it made the largest variant 280 bytes past the second's,
    /// which is `clippy::large_enum_variant`'s complaint and a real cost, since
    /// every `SceneResult` the frame builds pays for the widest arm and most arms
    /// are not this one.
    AvatarProfile(Box<SceneAvatarProfile>),
    /// `UserManagementModule.GetUserData(query, 500, 1)` (276-323 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) answered (Q920, row P6.46):
    /// the users the (26) search found, in the order the pin's two passes
    /// produced them — every account the account service answered first, each
    /// its own id in `found` (304), then every cache entry whose first or last
    /// name starts with the lower-cased query and whose id the account pass did
    /// not already hold (309-319).
    ///
    /// A region with no account service answers an **empty** list and not
    /// [`SceneReply::Missing`]: the pin's guard at 278-279 returns
    /// `new List<UserData>()` before either pass runs, and
    /// `SendAvatarPickerReply` then writes a (28) whose count byte is zero
    /// (3106-3112). So an enabled module always answers a (26) with a (28),
    /// whether or not the grid has an account server, and [`SceneReply::Missing`]
    /// there would send nothing at all.
    ///
    /// The one configuration in which nothing goes out is one with no
    /// subscriber: `AddRegion` subscribes `OnNewClient` only from an enabled
    /// module (`UserManagementModule.cs` 121-136, the test at 123) and
    /// `EventManager_OnNewClient` subscribes `OnAvatarPickerRequest` only from
    /// there (190-195, the `+=` at 194), so `[Modules] UserManagementModule`
    /// naming neither module — or no `[Modules]` section at all, which throws out
    /// of `Initialise` at 97 and is caught by `DotNetCorePluginLoader.cs`
    /// 190-194 — leaves a (26) with no handler and no reply. The region answers
    /// that with [`SceneReply::Missing`] and not with the empty list, because the
    /// empty list is what an *enabled* module with no account service answers and
    /// it puts a (28) on the wire.
    ///
    /// The region cuts the list to **500** rows, `UserManagementModule.cs` 245's
    /// `GetUserData(query, 500, 1)` being the pin's own stated page size, and
    /// each name is cut to the (28)'s one-byte field width by the circuit, under
    /// `region.avatar-picker-rows` and `client.avatar-picker-name-bytes`. The 500
    /// is intent rather than a limit in force: `GetUserData`'s body (276-323)
    /// never reads `page_size` or `page_number`, so the pin has no paging in this
    /// door at all and would answer every match it found.
    AvatarPicker(Vec<ScenePickerUser>),
}

/// The frame did not take a post: a full inbound queue or a stopped frame.
/// A missing record is [`SceneReply::Missing`], never this.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SceneRefused;

pub type SceneResult = Result<SceneReply, SceneRefused>;

/// Where a marked driver stands with the durable write (Q759 FIX 7).
///
/// The fifth FIX marked a local create's whole driver and the sixth narrowed the
/// mark to the write, but both left the mark **on from the moment the driver was
/// built**, which is wider than the write in the other direction: a create's
/// driver opens with the duplicate-name read (`GroupsModule.cs` 972-976) and the
/// level gate (981-988), and either can stall on the store. A circuit that went
/// away during one of them was waited out across a read that had written nothing,
/// retaining a worker and an admitted request for a write that never came.
///
/// The phase is what tells the two apart. A driver is `WritePhase::Pending`
/// until it has taken one of the region's shared [`CreateWriteSlots`] places and
/// entered `GroupsService.CreateGroup`, and it is `WritePhase::Writing` only
/// while it holds that place. Pending is cancellable: the preliminary reads and
/// the wait for a place have written nothing, so a circuit that goes away takes
/// the driver with it. Writing is waited out, because dropping it between two of
/// the store's six statements leaves the name taken with no founder in it
/// (`GroupsService.cs` 197-212). Done is cancellable again — the write is in the
/// store and the rest only prepares a reply for a viewer who is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WritePhase {
    /// Before the durable write: a preliminary read, the level gate, or the wait
    /// for a shared place. A circuit that goes away cancels the driver.
    Pending,
    /// Inside the durable write, holding one shared place. A circuit that goes
    /// away waits it out.
    Writing,
    /// The write returned and its place is given back. Cancellable again.
    Done,
}

/// A marked driver's hold on its circuit's worker (Q759 FIX 6, narrowed by FIX 7).
///
/// The sixth FIX's problem was the reply-only reads: `create_parts` answers the
/// (340) at `GroupsModule.cs` 1013 and then reads the founder's group data and
/// the membership rows behind it (`SendAgentGroupDataUpdate` 1529-1556), and the
/// account read inside the first of those carries a 30-second timeout on the
/// configured account service (`names.rs`'s `account`, through `grid.rs`'s
/// `account_name`). A circuit that went away therefore retained its worker — one
/// worker and one admitted request per departed circuit, and every circuit gets a
/// fresh worker and counter (`spawn_group_requests`), so `client.group-requests`'
/// eight bound nothing aggregate — solely to build a reply no viewer would read.
///
/// The hold is the durable write and nothing around it: not the reads in front of
/// it and not the reply behind it. The driver holds the releasing half
/// ([`WriteHoldRelease`]), marks itself `WritePhase::Writing` the moment it
/// takes one of the region's shared [`CreateWriteSlots`] places, and gives the
/// hold up when `GroupsService.CreateGroup`'s last statement returns
/// (`GroupsService.cs` 197-212). A circuit that goes away cancels the driver
/// while it is `WritePhase::Pending`, waits it out only while it is
/// `WritePhase::Writing`, and cancels it again once it is
/// `WritePhase::Done`.
///
/// What bounds the retention across circuits is therefore not this hold — one per
/// driver, and one driver per circuit — but the shared places it must take before
/// it may write: a worker is retained only while its driver holds one, and there
/// are [`CreateWriteSlots::total`] of them for the whole region. See that type
/// and `groups.create-write-slots`.
///
/// A `watch` and not a bare flag or a `Notify`, so a worker already waiting wakes
/// the moment the write ends and one that arrives after it reads the settled
/// value instead of missing a notification.
pub struct WriteHold {
    /// Where the driver stands. The driver's half sends `WritePhase::Writing`
    /// when it takes a place and `WritePhase::Done` when the write returns, and
    /// dropping that half — a driver refused before its write, which never marks
    /// itself — resolves a waiting [`WriteHold::wait`] the same way.
    state: watch::Receiver<WritePhase>,
}

impl WriteHold {
    /// The pair a marked driver and its circuit's worker share. The driver starts
    /// `WritePhase::Pending`: it has written nothing yet, and a circuit that
    /// goes away before it does cancels it (Q759 FIX 7).
    pub fn channel() -> (WriteHoldRelease, Self) {
        let (state, receiver) = watch::channel(WritePhase::Pending);
        (WriteHoldRelease { state }, Self { state: receiver })
    }

    /// Whether the driver holds one of the region's shared write places and is
    /// inside the durable write — the only phase a circuit that goes away is
    /// waited out across.
    pub fn holding(&self) -> bool {
        matches!(*self.state.borrow(), WritePhase::Writing)
    }

    /// Resolve when the hold is given up, or when the driver ends without giving
    /// it up: a driver refused before its write — a duplicate name, a level gate
    /// — drops the releasing half and a wait ends with it rather than hanging on
    /// a write that never ran. `None`, an unmarked driver, resolves at once; its
    /// circuit's gone branch drops it before this is read, so the immediate
    /// answer costs nothing.
    pub async fn wait(hold: &mut Option<Self>) {
        let Some(hold) = hold.as_mut() else { return };
        loop {
            if matches!(*hold.state.borrow_and_update(), WritePhase::Done) {
                return;
            }
            // A send wakes this, and a dropped releasing half ends it; either
            // way the write is over or never coming, so the wait returns.
            if hold.state.changed().await.is_err() {
                return;
            }
        }
    }
}

/// The driver's half of a [`WriteHold`]: it marks the driver as writing when it
/// takes a shared place, gives the hold up when the durable write finishes, and
/// resolving a waiting [`WriteHold::wait`] when it is dropped — a driver that
/// ends before it ever writes — so the worker is never held on a write that will
/// not come.
pub struct WriteHoldRelease {
    state: watch::Sender<WritePhase>,
}

impl WriteHoldRelease {
    /// The driver has taken one of the region's shared [`CreateWriteSlots`]
    /// places and is inside `GroupsService.CreateGroup`, or the region has
    /// marked a post whose arm it will run whole: the group notice's create path
    /// (Q942's FIX 1) marks the hold synchronously with the post and spans the
    /// store write and the member walk together. From here a circuit that goes
    /// away is waited out across the work.
    ///
    /// Takes the half by reference and not by value: the same half gives the hold
    /// up when the write returns, and a driver that is refused before it writes
    /// drops it instead, which resolves a waiting [`WriteHold::wait`] the same
    /// way. The circuit may already be gone, which is not an error — nothing is
    /// left reading a phase no circuit reads.
    pub fn begin(&self) {
        let _ = self.state.send(WritePhase::Writing);
    }

    /// The durable write has finished and the place is given back. The circuit
    /// may already be gone, which is not an error: nothing is left waiting on a
    /// hold no circuit reads, and the send's own receiver may be dropped with it.
    pub fn release(self) {
        let _ = self.state.send(WritePhase::Done);
    }
}

/// How many durable group creates one region's store runs at once (Q759 FIX 7).
///
/// Four, against the store pool's eight connections (`db.pool`,
/// `crates/ferroan-db/src/limits.rs`): enough that a create behind a busy store
/// still makes progress while three others run, and few enough that the workers a
/// region retains for circuits that have gone away are bounded at four and not at
/// one per circuit. The figure is Ferroan's own under AGENTS.md section 6 — the
/// pin bounds none of this path, its `JobEngine` running one job per client
/// (`JobEngine.cs` 71, 75-81) over a 5000-job collection whose overflow is dropped
/// with a warning (182-215) while its SQLite store serialises writers itself.
pub const MAX_CREATE_WRITE_SLOTS: usize = 4;

/// One region's shared places for the durable group creates it has begun
/// (Q759 FIX 7).
///
/// A create against the local connector writes the group and then its three roles
/// and its founder's membership as six separate statements with no transaction
/// around them (`GroupsService.cs` 197-212), so a driver cancelled between two of
/// them leaves the name taken with no founder in it and every later create of
/// that name refused as a duplicate. A circuit that goes away is therefore waited
/// out across the write — but waiting one out per departed circuit retains one
/// worker and one admitted request each, and every circuit gets a fresh worker
/// and a fresh counter (`spawn_group_requests`, `client.group-requests`), so the
/// eight-request figure never sees their combined total.
///
/// The places are that combined total. A driver takes one **before** it begins
/// the durable write and gives it back when the write returns, so a worker is
/// retained only while its driver holds a place and at most [`total`](Self::total)
/// workers can be retained across every circuit of the region. Everything in
/// front of the place — the duplicate-name read, the level gate, and the wait for
/// the place itself — stays cancellable, so a circuit that goes away during any of
/// them costs nothing and writes nothing.
///
/// The budget is shared by cloning the `Arc` around it and not by building a
/// second one: the region holds that `Arc` inside its local groups source, so
/// every clone of the client — one per circuit — spends from the same figure and
/// not from one each.
///
/// A create past the figure **waits and is not refused**: the pin admits every
/// create its gates allow, and refusing one here would refuse what the reference
/// accepts. The wait is reported under `groups.create-write-slots` when it
/// happens, which is what makes a busy store visible rather than silent.
pub struct CreateWriteSlots {
    slots: Arc<Semaphore>,
    /// The configured figure, which a semaphore does not answer with: the report
    /// names the bound it was given and the places held when it was crossed.
    total: usize,
}

impl CreateWriteSlots {
    /// The region's budget: [`MAX_CREATE_WRITE_SLOTS`] places.
    pub fn new() -> Self {
        Self::with_total(MAX_CREATE_WRITE_SLOTS)
    }

    /// A budget of `total` places. The test door, and the only reason `total` is
    /// a field and not read off the semaphore.
    pub fn with_total(total: usize) -> Self {
        Self {
            slots: Arc::new(Semaphore::new(total)),
            total,
        }
    }

    /// The configured figure.
    pub fn total(&self) -> usize {
        self.total
    }

    /// How many places are held now, which is the observed figure the report
    /// names beside the configured one.
    pub fn held(&self) -> usize {
        self.total.saturating_sub(self.slots.available_permits())
    }

    /// One place, waiting for one when every place is held and reporting that
    /// wait under `groups.create-write-slots`.
    ///
    /// `None` only when the semaphore has been closed, which nothing in this
    /// process does: the region's budget is built when the local store opens and
    /// lives as long as the `Arc` the client holds. This crate has no logger of
    /// its own, so the caller logs the fact where a logger is wired and answers
    /// the create as an unmarked one — cancelled with its circuit rather than
    /// retained without a place, the figure not bounding a retention it did not
    /// authorise.
    ///
    /// The wait is cancel-safe: a driver dropped while it waits for a place, its
    /// circuit having gone, gives up its claim and leaks none. That is what makes
    /// the wait cancellable at all, and it is the whole of Q759's seventh FIX
    /// taken here — everything in front of the durable write costs nothing when
    /// the circuit leaves.
    pub async fn take(&self) -> Option<OwnedSemaphorePermit> {
        if let Ok(permit) = self.slots.clone().try_acquire_owned() {
            return Some(permit);
        }
        ferroan_diag::hit(&ferroan_diag::Hit {
            id: ferroan_diag::GROUPS_CREATE_WRITE_SLOTS,
            kind: ferroan_diag::Kind::Soft,
            configured: self.total as u64,
            observed: self.held() as u64,
            action: ferroan_diag::Action::Delay,
            route: "group-create",
            agent_id: None,
        });
        self.slots.clone().acquire_owned().await.ok()
    }
}

impl Default for CreateWriteSlots {
    fn default() -> Self {
        Self::new()
    }
}

/// A scene post that has already been made. The circuit awaits the answer
/// on its own task, so a tokio worker never blocks on the frame thread (D6,
/// D39). A post with no answer, or one the frame refused, is `Ready`.
pub enum SceneAnswer {
    Ready(SceneResult),
    Waiting(std::pin::Pin<Box<dyn std::future::Future<Output = SceneResult> + Send>>),
    /// A post whose answer leaves in more than one part (Q759 FIX 2): the
    /// driver runs the region's work and pushes each part onto the receiver as
    /// it becomes available, ending after the last, and the receiver gives
    /// `None` once every part has been read.
    ///
    /// Two posts reach this shape and no other. `GroupsModule.CreateGroup`
    /// sends the (340) at 1013, then `SendAgentGroupDataUpdate` reaches
    /// 1640-1649 for the 387 and the title and only then 1552 for the
    /// membership rows, and each of the three is available at a different
    /// moment behind a different read. Carrying all three in one
    /// [`SceneResult`] made the viewer wait for an account lookup that has
    /// nothing to do with its create, and made a failure of the last read throw
    /// away the other two. The group notice's create path (Q942's FIX 1)
    /// reaches it for the other reason — ordering, not multiplicity: the pin
    /// runs the notice on the client's one job queue, so the region answers it
    /// only when the arm's work is done and a (58) list request the viewer
    /// sends just after cannot overtake. Its one part carries the arm's end,
    /// and the post's void answer closure drops it as the pin's `void` arm
    /// reaches no packet.
    ///
    /// The caller drives the driver and reads the parts together, sending each
    /// part the moment it arrives; [`SceneAnswer::reply`] has no single answer
    /// for this shape and refuses it, so a caller that cannot express the parts
    /// sends no packet rather than one part of three.
    ///
    /// The third field says what a circuit that goes away costs the driver
    /// (Q759's fifth FIX, narrowed by its sixth and seventh). `None` cancels it
    /// with the worker, which is what [`spawn_group_requests`] has done since its
    /// first FIX and what a driver reaching another grid over HTTP must keep
    /// being: such a driver can hang for as long as that grid takes, and a task
    /// retained per disconnected circuit is the leak the one queue was built to
    /// end. `Some` carries a [`WriteHold`] marking a driver whose writes belong to
    /// the store this process owns, so cancelling it between two of them leaves
    /// the store holding what no viewer asked for.
    ///
    /// The mark is not a claim that the write has begun (Q759's seventh FIX). It
    /// says the driver *may* begin one here, and the hold carries the phase that
    /// says when it has: [`spawn_group_requests`] releases the queue either way
    /// and then waits the driver out only while the phase is the write itself —
    /// not during the duplicate-name read or the level gate in front of it, and
    /// not during the reply-only reads behind it — dropping it at either end. The
    /// pin's engine lets a running action finish because it has no other choice
    /// (`JobEngine.cs` 225, 246); the hold is how much of that finish Ferroan owes
    /// a disconnected circuit, and the shared [`CreateWriteSlots`] places the
    /// driver must take before it may write are what bound that debt across every
    /// circuit of the region.
    Parts(
        std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>,
        mpsc::Receiver<SceneResult>,
        Option<WriteHold>,
    ),
}

impl SceneAnswer {
    pub fn wait(future: impl std::future::Future<Output = SceneResult> + Send + 'static) -> Self {
        Self::Waiting(Box::pin(future))
    }

    /// Build a [`SceneAnswer::Parts`] from a driver and the channel its parts
    /// arrive on. The bound is the region's, which owns the sending half.
    ///
    /// The driver is cancelled when its circuit goes. That is right for a driver
    /// that has written nothing of the region's own yet — a duplicate name is
    /// refused before the service is asked, a level gate refuses before the
    /// store is touched — and for one whose writes belong to another grid, which
    /// this process cannot finish and must not wait for. A driver that has begun
    /// writing here is built by [`Self::parts_holding_writes`].
    pub fn parts(
        driver: impl std::future::Future<Output = ()> + Send + 'static,
        parts: mpsc::Receiver<SceneResult>,
    ) -> Self {
        Self::Parts(Box::pin(driver), parts, None)
    }

    /// Build a [`SceneAnswer::Parts`] whose driver writes into the store this
    /// process owns and which a circuit that goes away must therefore be allowed
    /// to finish that write before it is dropped (Q759's fifth FIX, narrowed by
    /// its sixth and seventh).
    ///
    /// The pin's stopped engine has no branch of its own here: `Stop()` cancels
    /// the token its worker waits on and disposes the collection the jobs are on
    /// (`JobEngine.cs` 110-124), and `ProcessRequests` runs `currentJob.Action()`
    /// to completion with no cancellation point inside it (225, 246). For
    /// `GroupsService.CreateGroup` that action is the group row and then the
    /// three roles and the founder's membership as separate statements
    /// (`GroupsService.cs` 197-212), so an engine that cancelled mid-action — or
    /// a driver cancelled between two of those statements — leaves the name
    /// taken with no founder in it, and the next create of that name is refused
    /// as a duplicate forever after.
    ///
    /// The hold the worker waits on spans the write and nothing around it. The
    /// driver is built `WritePhase::Pending` and marks itself writing only when
    /// it takes one of the region's shared [`CreateWriteSlots`] places, so a
    /// circuit that goes away during the duplicate-name read or the level gate in
    /// front of the write — or while waiting for a place — cancels the driver
    /// instead of retaining it across a read that wrote nothing. The hold is given
    /// up the moment that last statement returns, and not when the driver ends:
    /// what follows the write is the reply-only reads — the founder's group data
    /// and the membership rows — and a circuit that has gone away has no viewer to
    /// read them. The worker drops the driver there, cancelling the account read
    /// behind them with it.
    ///
    /// The group notice's arm (Q942's FIX 1) takes the mark the other way and
    /// wider: `group_notice_post` marks the hold synchronously with the post and
    /// gives it up when the whole arm returns, because the worker polls the gone
    /// arm first and a mark taken inside the driver would leave the window
    /// between the two open — a circuit going away inside it would cancel the
    /// notice before it started, and the pin's dequeued action has no such
    /// window. What that retention costs across departed circuits is bounded the
    /// same way and not by this worker: the region holds the notice's place
    /// (`region.group-notice-posts`) for the whole arm.
    ///
    /// What the wait costs across circuits is the places, and not the drivers:
    /// the worker releases the queue behind the request the moment the circuit
    /// goes, marked or not, and a driver is retained only while it holds one of
    /// the region's places — a create's write slot or the notice's post — so the
    /// workers retained for the whole region are bounded by those figures and
    /// not by the count of circuits that left.
    pub fn parts_holding_writes(
        driver: impl std::future::Future<Output = ()> + Send + 'static,
        parts: mpsc::Receiver<SceneResult>,
        hold: WriteHold,
    ) -> Self {
        Self::Parts(Box::pin(driver), parts, Some(hold))
    }

    /// The frame did not take the post (a full queue or a stopped frame).
    pub fn refused(&self) -> bool {
        match self {
            Self::Ready(Err(SceneRefused)) => true,
            // A parts answer is not a refusal the frame made; it is a shape
            // [`Self::reply`] cannot answer. Reported as one so a caller that
            // asks either way is told the post produced no answer it can use.
            Self::Parts(_, _, _) => true,
            Self::Ready(_) | Self::Waiting(_) => false,
        }
    }

    pub async fn reply(self) -> SceneResult {
        match self {
            Self::Ready(result) => result,
            Self::Waiting(future) => future.await,
            Self::Parts(mut driver, mut parts, _) => {
                // Unreachable from the one caller that raises a parts answer:
                // the circuit's group worker takes the two pieces apart and
                // sends every part. Reached anyway, the driver still runs, so
                // the region's work is not lost unstarted, and every part is
                // read and dropped so the driver is never left blocked on a
                // receiver nobody holds. The answer is then the refusal, which
                // sends no packet: a caller that cannot express three parts is
                // told the post produced no answer rather than handed one of
                // the three and left to guess at the other two.
                driver.as_mut().await;
                while parts.recv().await.is_some() {}
                Err(SceneRefused)
            }
        }
    }
}

impl From<SceneResult> for SceneAnswer {
    fn from(result: SceneResult) -> Self {
        Self::Ready(result)
    }
}

impl std::fmt::Debug for SceneAnswer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Ready(result) => formatter.debug_tuple("Ready").field(result).finish(),
            Self::Waiting(_) => formatter.write_str("Waiting"),
            Self::Parts(_, parts, _) => formatter
                .debug_tuple("Parts")
                .field(&format_args!("{} part(s) queued", parts.len()))
                .finish(),
        }
    }
}

/// Post one call to the frame. The post is made before this returns.
pub type LoginScene = Arc<dyn Fn(Uuid, SceneCall) -> SceneAnswer + Send + Sync>;

/// One circuit's 386 bridges. `tx` carries a finished answer to the serve
/// loop's channel arm; `inflight` counts the bridges running now against
/// [`MAX_GROUP_UPDATES`]. The serve loop creates it with the login scene; a
/// circuit the region has not armed has no bridges and no channel.
#[derive(Clone)]
struct GroupUpdates {
    tx: mpsc::Sender<SceneAgentData>,
    inflight: Arc<AtomicUsize>,
}

/// One circuit's group request bridges (Q758, and the 366 Q762 added): the
/// 368, 237, 366, 375 and 351, and Q759's 339, 341 and 370, which are
/// registered async at `LLClientView.cs` 8683 and 8686-8688 on the pin's same
/// engine.
///
/// Q759's first FIX replaced the shape Q758 gave them. Each request used to get
/// its own task, so a viewer's later edit could finish before an earlier one and
/// overwrite it; the pin registers all eight on one client queue
/// (`LLClientView.cs` 555) whose concurrency is 1 (`JobEngine.cs` 71, 75-81) and
/// which runs one action to completion (246) before it takes the next. `jobs` is
/// that queue, sized to [`MAX_GROUP_REQUESTS`], and the channel its finished
/// answers arrive on is the worker's own. [`Self::inflight`] counts what the
/// queue has admitted and not finished, exactly as before, so the bound and its
/// `client.group-requests` readout are unchanged.
#[derive(Clone)]
struct GroupRequests {
    /// The one queue, bounded by [`MAX_GROUP_REQUESTS`]. The serve loop holds
    /// the only sender, inside [`State`], which is what ends the worker when the
    /// circuit does; [`spawn_group_requests`] holds the other copy it drops when
    /// it returns. The answers channel's sender stays with the worker and not
    /// with this: a second sender here would keep the answers channel open after
    /// the serve loop had gone, and the worker's check for that is the channel
    /// being closed — which since Q759 FIX 1 it selects on instead of only
    /// noticing between jobs, so a circuit that goes while a reply is outstanding
    /// ends the worker at once.
    jobs: mpsc::Sender<GroupJob>,
    inflight: Arc<AtomicUsize>,
}

/// One group request on the circuit's one queue (Q759 FIX 1): the post to make,
/// whose agent it is for, and the mapping from its answer to the packets the
/// serve loop queues.
///
/// The agent rides the job and not the worker, as the pin's action captures the
/// `LLClientView` that submitted it (`JobEngine.cs` 182-215, `LLClientView.cs`
/// 786) rather than the worker being told whose it is. One circuit is one agent,
/// so the two figures are the same; carrying it here keeps
/// [`State::request_group`]'s arguments as they were.
///
/// `answer` is [`Fn`] and not [`FnOnce`] because a create that took answers in
/// parts (Q759 FIX 2) and the worker calls it once per part. Every group caller
/// writes a closure over copied captures, so the stronger bound costs none of
/// them a change.
struct GroupJob {
    agent: Uuid,
    call: SceneCall,
    answer: Box<dyn Fn(SceneResult) -> Option<GroupRequest> + Send>,
}

/// One finished group request's answer, on the channel the serve loop reads.
/// The three that carry ids the reply echoes carry them here rather than in the
/// [`SceneReply`], so the serve loop needs no per-request state beside this.
#[derive(Clone, Debug)]
enum GroupRequest {
    /// `ActivateGroup` (368).
    Activate(SceneGroupUpdate),
    /// `UUIDGroupNameRequest` (237): one name per requested id, in order.
    Names(Vec<(Uuid, String)>),
    /// `GroupMembersRequest` (366) (Q762): the ids the 367s echo and the whole
    /// member list, which [`State::send_group_members`] cuts into blocks of 25.
    /// The list rides the answer whole rather than already cut, because the pin
    /// cuts it inside the handler that holds the total — `memberCount` (11950)
    /// is read once, before the loop, and written into every block's
    /// `GroupData.MemberCount` (11967) — and a cut that lost the total would
    /// have to carry it beside every block anyway.
    Members {
        group: Uuid,
        request_id: Uuid,
        members: Vec<SceneGroupMember>,
    },
    /// `GroupTitlesRequest` (375): the ids the 376 echoes and the title list.
    Titles {
        group: Uuid,
        request_id: Uuid,
        titles: Vec<SceneGroupTitle>,
    },
    /// `GroupProfileRequest` (351): the group the request asked for and the
    /// profile the region answered with. The id rides the answer because the
    /// rewind a sent 352 runs compares it with the id the stamp holds
    /// (`LLClientView.cs` 11937), and a reply that arrives after a newer
    /// request for another group must not move that group's stamp.
    Profile {
        group: Uuid,
        profile: SceneGroupProfile,
    },
    /// `CreateGroupRequest` (339), the first of a create's three points: the
    /// (340)'s three fields, sent at `GroupsModule.cs` 1013 before the founder's
    /// data is read at all (Q759 FIX 2).
    Create(SceneGroupReply),
    /// The second of a create's three points (Q759 FIX 2): the (387) and the
    /// title, which `SendDataUpdate` reaches at 1640-1649 and the circuit posts
    /// between the 387 and the rows.
    CreateAgentData(SceneAgentData, String),
    /// The third of a create's three points (Q759 FIX 2): the membership rows
    /// `SendAgentGroupDataUpdate` reads at 1552. A create whose rows cannot be
    /// read sends no message of this shape at all, which is the pin's — the
    /// exception leaves 1554-1555 unsent and the 387 and the title are already
    /// out by then.
    CreateMemberships(Vec<SceneGroupMembership>),
    /// `UpdateGroupInfo` (341): the alert text a false return raises (Q759).
    Update(String),
    /// `GroupNoticesListRequest` (58): the group the (59) echoes and the rows it
    /// carries. The id rides the answer because the serve loop holds no
    /// per-request state, as the profile's does — but not because the pin tests
    /// them: `HandleGroupNoticesListRequest` (12135-12167) echoes the request's
    /// own group without comparing it with anything.
    Notices {
        group: Uuid,
        notices: Vec<SceneGroupNotice>,
    },
}

/// One circuit's avatar-properties bridges (Q885, row P5.47d): the viewer's
/// (169) for a bot, on a slot-and-task shape of its own — [`GroupRequests`]
/// became slot-and-worker with Q759's first FIX — and counting against
/// [`MAX_AVATAR_PROPERTIES`] rather than [`MAX_GROUP_REQUESTS`].
///
/// It is its own queue and not the [`AsyncEngine`] below, and the difference is
/// where the answer comes from. `AsyncEngine` exists because the pin runs the
/// (261) methods and the (42), (176) and friends on one job queue over one
/// dictionary, so a later call cannot overtake an earlier one; the (169) is
/// registered async on that same engine (`LLClientView.cs` 8542) and answers
/// from a different place — the region frame, not a service — and holds no HTTP
/// call whose ordering with anything else matters. A cap shared between the two
/// would let a flood of profile reads take slots the frame post had not used, and
/// the pin's one queue is not a reason to publish one bound where Ferroan
/// publishes two.
#[derive(Clone)]
struct AvatarPropertiesBridges {
    tx: mpsc::Sender<AvatarPropertiesAnswer>,
    inflight: Arc<AtomicUsize>,
}

/// One finished avatar-properties answer, on the channel the serve loop reads.
///
/// The bot's id rides the answer rather than any per-request state on the
/// circuit, for the reason [`GroupRequest::Profile`] carries its group:
/// `SendAvatarProperties` writes it to the reply's own `AgentData.AvatarID`
/// (`LLClientView.cs` 3386) and not the requester's, and the circuit does not
/// hold the packet it was asked from by the time the frame answers.
#[derive(Clone, Debug)]
enum AvatarPropertiesAnswer {
    /// One finished (169), as the whole of what the pin's two arms hand to
    /// `SendAvatarProperties` and `SendAvatarInterestsReply`.
    ///
    /// Q885's NPC arm (1647-1655) and Q921's resident route (1657-1740) are one
    /// variant and not two, because at the pin they are one pair of senders: both
    /// call `SendAvatarProperties` (3380-3397) and `SendAvatarInterestsReply`
    /// (13422-13436), and the NPC arm's six fixed arguments are the same two
    /// packets' fields with literals in them. A variant per arm would have been
    /// two doors onto one builder, and the resident route needs the (173) beside
    /// them where the NPC arm sends none (`groups: None`).
    Profile(SceneAvatarProfile),
}

/// One circuit's `m_asyncPacketProcess` engine (Q862's bridge, Q860's fix): the
/// one bounded queue every generic-message method goes on, the one worker task
/// that drains it, and each row's own count of the jobs it has admitted and not
/// yet finished. Created with the login scene in the serve loop.
///
/// C# has one engine per client and not one per module. `PacketType.GenericMessage`
/// sits in the static table as `new(HandleGenericMessage, true)`
/// (`LLClientView.cs` 8536), so `ProcessPacketMethod` (777-791) queues the whole
/// handler onto `m_asyncPacketProcess` (786), and that engine is
/// `new JobEngine(name, name, 5000)` (555) with `m_concurrency` left at its
/// default of 1 (`JobEngine.cs` 71, 75-81) over a `BlockingCollection<Job>` of
/// 5000 (66), running one action to completion (246) before it takes the next.
/// `HandleGenericMessage` (8983-9014) looks the method up in the one dictionary
/// every module fills (380, 765-770) and invokes the handler it found inline at
/// 9006, so `PresenceModule`'s `requestonlinenotification` (`PresenceModule.cs`
/// 113, whose lookup at 124 asks the presence service) and `UserProfileModule`'s
/// four reads (`UserProfileModule.cs` 433, 439, 440 and 445, whose classifieds
/// call is at 563) are **one** queue and **one** worker at the pin: while a
/// classifieds call is pending at 563 a later presence lookup cannot start at
/// 124. Two workers here — the shape the two rows had before this fix — let the
/// later one overtake the earlier one and let its reply reach the viewer first,
/// so both halves go on this one queue and one task drains it, and the answers
/// come back on one channel so the serve loop queues their packets in the order
/// the jobs ran.
///
/// Each row keeps its own count and its own readout, and the queue is sized to
/// hold the three caps ([`ASYNC_QUEUE`]), because the pin's single 5000-job queue
/// is one bound and Ferroan publishes three. The seven group requests are registered
/// `true` on the pin's same engine (8534 and 8680-8688), and Q759's first FIX
/// gave them their own one-worker queue ([`spawn_group_requests`]) rather than
/// folding them into this one: the two carry different bounds and different
/// readouts, and a flood of generic messages therefore cannot starve group
/// handling for a client here. What the two share is the shape — one task
/// draining one bounded queue in the order the viewer posted, and answers coming
/// back on one channel so the serve loop queues their packets in that order.
#[derive(Clone)]
struct AsyncEngine {
    /// The one queue, bounded by [`ASYNC_QUEUE`]. One sender and not one per
    /// bridge: all three reach it by cloning the engine, so a job is on the
    /// queue whether Q862's method, Q860's read, Q861's write or Q920's picker
    /// raised it. The worker
    /// holds the receiver and the answer sender, and the serve loop holds the
    /// answer receiver and, inside [`State`], the engine's only job sender — which
    /// is what ends the worker when the circuit does.
    jobs: mpsc::Sender<AsyncJob>,
    /// Q862's presence jobs admitted and not finished, against
    /// [`MAX_GENERIC_REQUESTS`] and `client.generic-requests`.
    presence: Arc<AtomicUsize>,
    /// Q860's four reads and Q861's four writes admitted and not finished, against
    /// [`MAX_PROFILE_REQUESTS`] and `client.profile-requests`.
    profile: Arc<AtomicUsize>,
    /// Q920's (26) picker searches admitted and not finished, against
    /// [`MAX_AVATAR_PICKERS`] and `client.avatar-pickers`.
    picker: Arc<AtomicUsize>,
}

/// One generic-message job on the circuit's one queue, and which row raised it:
/// the worker lowers that row's count as its last instruction and reports a
/// refusal of that row's queue under that row's id.
/// Both variants are boxed and not inlined. Each carries a [`SceneCall`], the
/// region's whole call union, so neither variant is the small one and the queue
/// would carry the union per admitted job either way; boxing keeps the queue
/// itself at a pointer per job and leaves `clippy::large_enum_variant` nothing to
/// say about the pair. Q860 boxed the presence variant alone because the profile
/// row then held a method name and its arguments beside it, and Q861's four writes
/// put a [`SceneCall`] in that row too, so the box is no longer what makes the two
/// differ and both carry one.
enum AsyncJob {
    /// Q862's presence method (`circuit_presence.rs`).
    Presence(Box<GenericJob>),
    /// Q860's four profile reads and Q861's four profile writes
    /// (`circuit_profiles.rs`).
    Profile(Box<ProfileJob>),
    /// Q920's (26) avatar-picker search (`circuit_avatar_picker.rs`). It is on
    /// this queue and not on a spawned task as the (169) is, because
    /// `PacketType.AvatarPickerRequest` is registered async on the pin's same
    /// engine (`LLClientView.cs` 8567) and its handler holds an HTTP post to the
    /// account service, as the (261) methods do.
    Picker(Box<PickerJob>),
}

/// One queued (26) picker search (Q920): the call the worker makes, and the
/// `QueryID` the (28) has to echo. The id rides the job and not the call because
/// the region's answer carries the users and nothing else —
/// `UserManagementModule.HandleAvatarPickerRequest`
/// (`UserManagementModule.cs` 240-247 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`)
/// passes `RequestID` straight to `SendAvatarPickerReply`, which writes it at
/// offset 26 (`LLClientView.cs` 3104) — and the circuit does not hold the packet
/// by the time the region answers.
struct PickerJob {
    agent: Uuid,
    query_id: Uuid,
    call: SceneCall,
}

/// One finished (26) search's answer, carried inside [`AsyncAnswer`]: the id the
/// (28) echoes and the users it carries. A search that found nobody still
/// reaches it, as an empty list, because the pin sends the count=0 packet for an
/// empty list too (`LLClientView.cs` 3106-3112).
#[derive(Clone, Debug)]
struct PickerAnswer {
    query_id: Uuid,
    users: Vec<ScenePickerUser>,
}

/// One queued presence lookup (Q862): the call the worker makes and the way its
/// answer becomes a channel message. The worker owns the job, so a method that
/// answers nothing drops it here rather than on the circuit's own task.
struct GenericJob {
    agent: Uuid,
    call: SceneCall,
    answer: Box<dyn FnOnce(SceneResult) -> Option<GenericAnswer> + Send>,
}

/// One finished `GenericMessage` method's answer, carried inside [`AsyncAnswer`].
/// A method with nothing to send never reaches it: the bridge drops the answer
/// instead, as the pin's handlers do when both of their lists are empty.
#[derive(Clone, Debug)]
enum GenericAnswer {
    /// `PresenceModule.OnRequestOnlineNotification` (116-146).
    PresenceNotifications(ScenePresenceNotifications),
}

/// One finished generic-message job's answer, on the one channel the serve loop
/// reads (Q860's fix). One channel and not one per row is what keeps the two
/// rows' packets in the order the jobs ran: the pin invokes each handler inline
/// inside its one job (`LLClientView.cs` 9006) and each send goes onto the one
/// outbox, so a (42) the classifieds handler wrote before a later presence job
/// ran leaves before the (322) that job writes. Two channels here would hand the
/// serve loop a `select!` with both arms ready and let it take either, which is a
/// wire order the pin never produces.
#[derive(Clone, Debug)]
enum AsyncAnswer {
    /// Q862's presence method answered.
    Presence(GenericAnswer),
    /// Q860's four profile reads and Q861's four profile writes answered.
    Profile(ProfileRequest),
    /// Q920's (26) avatar-picker search answered.
    Picker(PickerAnswer),
}

/// One job the worker has to take to the region, Q860's read and Q861's write
/// alike: the scene call it makes. Q860's four reads arrive as a
/// `SceneCall::GenericMessage` whose method name and arguments have already been
/// through the pin's `ToLower().Trim()` and `Util.FieldToString` in
/// `State::request_profile_message` (`circuit_profiles.rs`), which the decode arm
/// calls; Q861's four writes carry the scene call their own packet decoded to.
/// Both are on the one engine in the pin, so both are one job here and one bound
/// between them.
struct ProfileJob {
    call: SceneCall,
}

/// One finished profile request's answer, on the channel the serve loop reads.
/// The target rides [`ProfileRequest::Classifieds`], [`ProfileRequest::Picks`]
/// and [`ProfileRequest::Notes`] because the reply packet's `TargetID` is the
/// avatar the request asked about and not the one that asked, so the serve loop
/// needs no per-request state beside this; a pick's thirteen fields all ride the
/// record.
#[derive(Clone, Debug)]
enum ProfileRequest {
    /// `avatarclassifiedsrequest`: the asked-about avatar and its classifieds.
    Classifieds {
        target: Uuid,
        classifieds: Vec<(Uuid, String)>,
    },
    /// `avatarnotesrequest`: the asked-about avatar and its notes.
    Notes { target: Uuid, notes: Option<String> },
    /// `avatarpicksrequest`: the asked-about avatar and its picks, unsorted.
    Picks {
        target: Uuid,
        picks: Vec<(Uuid, String)>,
    },
    /// `pickinforequest`: one pick record, position already parsed.
    PickInfo(ScenePickInfo),
    /// Q921: `classifieds_info_query`, one classified's fifteen cells. No target
    /// rides it, for the reason [`ProfileRequest::UserInfo`] gives: the (44)
    /// carries the circuit's own `AgentID` (`LLClientView.cs` 4323) and the
    /// classified the request asked about is a field of the record, not of the
    /// packet's envelope.
    ///
    /// Boxed for the reason [`ProfileRequest::AvatarProfile`] gives.
    ClassifiedInfo(Box<SceneClassifiedInfo>),
    /// Q921: `user_preferences_request`, the asker's own three preferences. No
    /// target rides it, because packet 400 carries the circuit's own agent and
    /// not one the request asked about.
    UserInfo {
        im_via_email: bool,
        visible: bool,
        email: String,
    },
    /// Q921: the (169)'s own answer, which only the (174) `AvatarPropertiesUpdate`
    /// produces on this route. `UserProfileModule.AvatarPropertiesUpdate` (1757-1785)
    /// ends by calling `RequestAvatarProperties(remoteClient, remoteClient.AgentId)`
    /// at 1785, so the write's job finishes with the page the refresh read and the
    /// serve loop frames it through the one door every other (171)/(172) pair on
    /// this family takes — the same `client.avatar-properties-outbound`
    /// reservation, the same task queue and the same order the pin's
    /// `OutPacket(cr, ThrottleOutPacketType.Task)` gives.
    ///
    /// Boxed because the profile is sixteen fields and this enum is one of the two
    /// the worker clones an answer into; [`SceneReply::AvatarProfile`] boxes the
    /// same value for the same reason.
    AvatarProfile(Box<SceneAvatarProfile>),
    /// Q861: `LLClientView.SendAgentAlertMessage` (3232-3244), which the module
    /// raises on the service's `false` return (`UserProfileModule.cs`
    /// 1466-1467, 846-847, 1364-1365 and 1504) and from two guards that are not
    /// on a `false` return — the note write's root-NPC test at 1445-1450, whose
    /// alert is 1448, and the classified delete's foreign branch at 834-838,
    /// whose alert at 836 is the one of those six that passes `modal` true. The
    /// text is the pin's own and the region holds none of the client stack's
    /// rules — the "/" a non-modal message gets, the receiving viewer's agent id,
    /// the 255-byte field — so those stay here.
    Alert { message: String, modal: bool },
}

/// Start one circuit's `m_asyncPacketProcess` engine and hand back its queue's
/// sender side and the channel its finished answers arrive on, for the serve
/// loop's select arm.
///
/// One worker and not a task per request, and **one** queue for all three rows
/// rather than a queue each: the pin's engine is built per client (`LLClientView.cs`
/// 555), leaves its concurrency at 1 (`JobEngine.cs` 71 and 75-81) and runs each
/// action to completion (246) before it takes the next, and `HandleGenericMessage`
/// invokes whichever handler the one dictionary named (9006) inside that job. So
/// the order the viewer posted is the order the lookups finish in, across Q862's
/// presence method, Q860's four reads and Q861's four writes alike, and an older
/// answer cannot land after a newer one — nor can a later presence notification
/// reach the viewer ahead of a classifieds reply that was asked for first.
///
/// The worker leaves with the circuit. The engine's only job sender rides in
/// [`State`], which the serve loop owns, so when the loop returns that sender goes
/// with it, the worker's `recv` ends and the task ends too; a circuit that has gone
/// is not answered for, and one whose serve loop has stopped draining the answers
/// is reported and left to the readout.
fn spawn_async_engine(
    scene: LoginScene,
    agent: Uuid,
) -> (AsyncEngine, mpsc::Receiver<AsyncAnswer>) {
    let (answers, answers_rx) = mpsc::channel(ASYNC_QUEUE);
    let (jobs, mut queue) = mpsc::channel::<AsyncJob>(ASYNC_QUEUE);
    let presence = Arc::new(AtomicUsize::new(0));
    let profile = Arc::new(AtomicUsize::new(0));
    let picker = Arc::new(AtomicUsize::new(0));
    let engine = AsyncEngine {
        jobs: jobs.clone(),
        presence: Arc::clone(&presence),
        profile: Arc::clone(&profile),
        picker: Arc::clone(&picker),
    };
    tokio::spawn(async move {
        while let Some(job) = queue.recv().await {
            // Which row raised this job, so the count it raised is the count this
            // loop lowers as its last instruction and a refusal of its queue is
            // reported under its own id.
            let raised = match &job {
                AsyncJob::Presence(_) => Row::Presence,
                AsyncJob::Profile(_) => Row::Profile,
                AsyncJob::Picker(_) => Row::Picker,
            };
            // A closed answer channel means the serve loop has gone and with it
            // the circuit, so nothing is asked and nothing is answered; the count
            // is still lowered, and the loop ends when the queue's own senders
            // have gone with it.
            let answer = if answers.is_closed() {
                None
            } else {
                match job {
                    // Each box is opened here and not in the pattern: a struct
                    // pattern does not deref through `Box` on its own.
                    AsyncJob::Presence(job) => {
                        let GenericJob {
                            agent,
                            call,
                            answer,
                        } = *job;
                        (answer)(scene(agent, call).reply().await).map(AsyncAnswer::Presence)
                    }
                    AsyncJob::Profile(job) => {
                        let ProfileJob { call } = *job;
                        circuit_profiles::answer_profile(scene(agent, call).reply().await)
                            .map(AsyncAnswer::Profile)
                    }
                    AsyncJob::Picker(job) => {
                        let PickerJob {
                            agent,
                            query_id,
                            call,
                        } = *job;
                        circuit_avatar_picker::answer_picker(
                            scene(agent, call).reply().await,
                            query_id,
                        )
                        .map(AsyncAnswer::Picker)
                    }
                }
            };
            if let Some(answer) = answer
                && let Err(error) = answers.try_send(answer)
            {
                match error {
                    mpsc::error::TrySendError::Full(_) => {
                        // Reachable, and the reason this channel carries an id of
                        // its own instead of reporting under the rows: the
                        // worker lowers a count when it **sends** an answer and not
                        // when the serve loop **drains** it, so a loop that is slow
                        // or stopped lets finished answers pile up while the counts
                        // fall back, and a later job's answer then finds the channel
                        // full. The rows' own full arms are unreachable by
                        // contrast, an admitted job occupying a slot of the same
                        // depth until the worker finishes it. The bound named here
                        // is this channel's and not a row's, since one channel
                        // carries all three rows and its depth is the three added.
                        ferroan_diag::drop_bound(
                            ferroan_diag::CLIENT_ASYNC_ANSWERS,
                            Kind::Hard,
                            ASYNC_QUEUE as u64,
                            ASYNC_QUEUE as u64 + 1,
                            "answers",
                        );
                    }
                    mpsc::error::TrySendError::Closed(_) => {}
                }
            }
            match raised {
                Row::Presence => {
                    presence.fetch_sub(1, Ordering::AcqRel);
                }
                Row::Profile => {
                    profile.fetch_sub(1, Ordering::AcqRel);
                }
                Row::Picker => {
                    picker.fetch_sub(1, Ordering::AcqRel);
                }
            }
        }
    });
    (engine, answers_rx)
}

/// Which row of [`AsyncEngine`] a job belongs to, so the worker lowers the count
/// that job raised and no other (Q920 made it three).
enum Row {
    Presence,
    Profile,
    Picker,
}

/// Start one circuit's group request queue and hand back its sender side and
/// the channel its finished answers arrive on, for the serve loop's select arm.
///
/// One worker and not a task per request (Q759 FIX 1). The pin registers all
/// seven group handlers on the client's one `m_asyncPacketProcess` engine
/// (`LLClientView.cs` 555, 8534, 8680-8688), whose concurrency is 1
/// (`JobEngine.cs` 71, 75-81) and which runs one action to completion (246)
/// before it takes the next, so a viewer's "accept notices on" followed by
/// "accept notices off" stores off and then on and never the reverse. A task per
/// request let the second finish first and leave the viewer's last choice
/// unstored. This is the shape [`spawn_async_engine`] already runs for the
/// generic-message queue and the profile rows, and the bound, its limit id and
/// what it counts are [`MAX_GROUP_REQUESTS`]'s and unchanged.
///
/// A request whose answer leaves in parts (Q759 FIX 2) is driven here as well:
/// the worker polls the region's driver and reads the parts together, queues
/// each one the moment it arrives, and takes the next request only after the
/// last part has been queued. The serve loop never waits on the worker: the
/// answers channel is the other way round, and a part that finds it full waits
/// for room rather than being dropped, because a dropped part is a packet the
/// viewer never sees.
///
/// Ending with the circuit is what this worker does when the circuit goes
/// (Q759 FIX 1), and it does so from every place it can be — standing between
/// requests, with a single reply outstanding, and between the parts of one. A
/// disconnected viewer whose service call has stalled would otherwise retain
/// this task and every request queued behind it. The pin's stopped engine
/// releases what it holds the same way: it cancels the token its worker waits on
/// (`JobEngine.cs` 110-111) and then disposes the collection the jobs are still
/// on (121-124). The requests left on this queue are lowered out of the bound's
/// count as they go, so the figure ends where it started.
///
/// The queue is released before the driver, not with it (Q759 FIX 5). A parts
/// answer marked as holding writes this region has already begun — one create
/// against the local connector, which stores the group and then writes its
/// three roles and its founder's membership as separate statements
/// (`GroupsService.cs` 197-212) — is waited out rather than dropped, because
/// dropping it between two of those statements leaves the name taken with no
/// founder in it and every later create of that name refused as a duplicate
/// (`group_bridge.rs`'s own duplicate read). The pin's engine has no branch
/// here: `Stop()` returns while `currentJob.Action()` runs and the action has no
/// cancellation point inside it (225, 246), so it always lets the running action
/// finish. An unmarked driver is still dropped, and so is a single-reply call:
/// one reaching another grid over HTTP can hang for as long as that grid takes,
/// and that grid's own engine finishes its own create whatever this region does
/// with the request.
///
/// The wait ends at the durable write's end, not at the driver's (Q759 FIX 6).
/// The mark the fifth FIX put on a driver was wider than the writes it protected:
/// `create_parts` answers the (340) and then reads the founder's group data and
/// the membership rows behind it, and the account read inside the first of those
/// can wait 30 seconds on the configured account service. A marked driver is now
/// waited out only until it gives its [`WriteHold`] up — the moment
/// `GroupsService.CreateGroup`'s last statement returns — and dropped there, so
/// the reply-only reads after the write are cancelled with it and not retained
/// for a viewer who is gone. Waiting out a marked driver therefore retains this
/// task for the store's own write and nothing after it; the queue behind it is
/// already gone and no new request is admitted, so across circuits the retention
/// is bounded by the durable write and not by an account service's patience.
/// `docs/found/Q759.md` records the change.
///
/// The wait begins at the durable write's beginning and not at the driver's
/// either (Q759 FIX 7). The sixth FIX's mark still ran from the moment the driver
/// was built, and a create's driver opens with the duplicate-name read
/// (`GroupsModule.cs` 972-976) and the level gate (981-988) before it writes
/// anything, either of which can stall on the store; a circuit that went away
/// during one was waited out across a read that had written nothing. It now waits
/// out only a driver that is *inside* the write, which is a phase the driver
/// reports and not a property of the answer — and a driver cannot be inside the
/// write without holding one of the region's shared [`CreateWriteSlots`] places,
/// so the workers retained across every departing circuit are bounded by that
/// figure (`groups.create-write-slots`) and not by the count of circuits that
/// left. The preliminary reads and the wait for a place are cancellable with the
/// driver.
///
/// The group notice's post (Q942's FIX 1) is the queue's second producer of
/// marked parts answers, and it orders against the queue rather than through it:
/// the pin runs the notice on the client's one job queue, so the region answers
/// it only when the arm's work is done and a (58) list request the viewer sends
/// just after cannot overtake it. Its mark is taken synchronously with the post
/// and spans the whole arm — the store write and the member walk together —
/// because this worker polls the gone arm first and a mark taken inside the
/// driver would leave the window between the two open, in which a circuit going
/// away would cancel the notice before it started; the pin's dequeued action has
/// no such window. The retention it costs is bounded the same way and not by
/// this worker: the region holds the notice's place (`region.group-notice-posts`)
/// for the whole arm, so at most that figure of notice drivers are retained
/// across every departing circuit.
fn spawn_group_requests(scene: LoginScene) -> (GroupRequests, mpsc::Receiver<GroupRequest>) {
    let (answers, answers_rx) = mpsc::channel(MAX_GROUP_REQUESTS);
    let (jobs, mut queue) = mpsc::channel::<GroupJob>(MAX_GROUP_REQUESTS);
    let inflight = Arc::new(AtomicUsize::new(0));
    let engine = GroupRequests {
        jobs: jobs.clone(),
        inflight: Arc::clone(&inflight),
    };
    tokio::spawn(async move {
        // `queue_group_answer` waits for room, which needs the sender mutably,
        // and a capture is not a binding that can be declared mutable where it
        // stands, so it is re-bound mutably here. The same sender, not another
        // one's: this is the only copy the worker holds.
        let mut answers = answers;
        // The circuit's end, made wakeable (Q759 FIX 1's open point). The serve
        // loop holds the answers channel's other half, so this resolves the
        // moment that loop returns and with it the circuit. It is the same fact
        // `answers.is_closed()` reads, and the reason a clone of the sender
        // rides here and nowhere else: `closed()` takes the sender by reference
        // and the worker's own is borrowed mutably by `queue_group_answer`, and
        // a clone is not a second party to the channel — closure is a property
        // of the receiver, and this copy never sends.
        let gone_sender = answers.clone();
        let mut gone = Box::pin(gone_sender.closed());
        // The body holds the receiver and not `jobs`, so the sender riding in
        // `State` is the queue's last: when the serve loop returns, that goes,
        // this `recv` ends and the task ends with the circuit. The circuit's end
        // is selected beside that `recv` and not only through it, because a
        // request held in the scene's answer keeps the worker off the `recv`
        // altogether and nothing else would tell it the circuit had gone.
        loop {
            let job = tokio::select! {
                biased;
                // The circuit went while the worker stood between requests:
                // nothing more is asked, and the queue behind it is released
                // below, as the pin's stopped engine releases the jobs still on
                // its collection when it disposes it (`JobEngine.cs` 121-124).
                _ = gone.as_mut() => break,
                taken = queue.recv() => match taken {
                    Some(job) => job,
                    // The queue's own senders have gone with the serve loop.
                    None => break,
                },
            };
            // A closed answer channel means the serve loop has gone and with it
            // the circuit, so nothing is asked and nothing is answered; the
            // count is still lowered, as it is for every admitted request. The
            // signal above is what makes that fact actionable while the worker
            // is inside a request; this is the read of it between requests.
            if answers.is_closed() {
                inflight.fetch_sub(1, Ordering::AcqRel);
                continue;
            }
            let GroupJob {
                agent,
                call,
                answer,
            } = job;
            // Set when the circuit goes inside this request, so the loop ends
            // and the count below is lowered once for the request it cancelled.
            let mut cancelled = false;
            match scene(agent, call) {
                SceneAnswer::Parts(mut driver, mut parts, mut hold) => {
                    // Set the moment the circuit goes, so the queue is released
                    // once and the branch below knows whether an answer still
                    // has anywhere to leave to.
                    let mut went = false;
                    // Two selects and not one. Waiting a driver out borrows the
                    // hold mutably and the branch that decides whether to wait
                    // for it reads the same hold, and one select cannot hold both
                    // borrows at once; splitting them by what the circuit has done
                    // costs nothing, and it is what makes the read fresh. A figure
                    // taken *above* a select is the driver's state before that
                    // select polled it, which is not the state a circuit going away
                    // finds: the select parks with the driver inside its write and
                    // is re-polled when the circuit goes, and nothing between the
                    // two polls recomputes a figure declared above it. Read inside
                    // the arm the figure is taken when the arm is selected —
                    // `biased` polls the gone arm first, so the driver has not been
                    // polled since, and it is the driver's own last state.
                    loop {
                        if went {
                            tokio::select! {
                                biased;
                                // Q759's sixth FIX: the durable write finished
                                // after the circuit went — or had already finished
                                // when it went. The group row and the three roles
                                // and the founder's membership are in the store
                                // (`GroupsService.cs` 197-212) and readable;
                                // everything the driver does next only prepares a
                                // reply for a viewer who is no longer there, behind
                                // an account read that can wait 30 seconds. The
                                // driver is dropped here and that read cancelled
                                // with it. A hold already given up resolves at once
                                // rather than stalling.
                                _ = WriteHold::wait(&mut hold) => break,
                                part = parts.recv() => {
                                    // A part behind a circuit that has gone has
                                    // nowhere to leave to, and `None` is the region
                                    // closing the channel behind a driver that has
                                    // ended.
                                    if part.is_none() {
                                        break;
                                    }
                                }
                                // The driver ran to its end, which ends the wait
                                // with it: it owns the half that sends, so ending it
                                // closed the channel, and what it left buffered is
                                // read out here rather than left behind.
                                _ = &mut driver => {
                                    while parts.recv().await.is_some() {}
                                    break;
                                }
                            }
                            continue;
                        }
                        tokio::select! {
                            biased;
                            // The circuit went while the region was still working.
                            // The queue behind this request is released at once and
                            // not with the driver, which is the order the pin's
                            // engine has: `Stop()` cancels the token and disposes
                            // the collection the jobs are on (`JobEngine.cs`
                            // 110-124) while `currentJob.Action()` runs on to its
                            // end (225, 246). What the driver then costs depends on
                            // what it has written. A driver that has not begun the
                            // durable write is dropped with the worker that holds
                            // it: the shape this worker's first FIX bought for an
                            // unmarked one reaching another grid, whose own engine
                            // finishes its own `CreateGroup` whatever this region
                            // does with the request, and the one Q759's seventh FIX
                            // widens to every driver — a local create's
                            // duplicate-name read (`GroupsModule.cs` 972-976), its
                            // level gate (981-988) and its wait for one of the
                            // region's shared `CreateWriteSlots` places have all
                            // written nothing, and retaining a worker per departed
                            // circuit across any of them is the aggregate figure
                            // `client.group-requests` never sees. Only a driver
                            // inside the write is waited out, and it is waited out
                            // only until the hold is given up.
                            _ = gone.as_mut() => {
                                went = true;
                                release_queued(&mut queue, &inflight);
                                if !hold.as_ref().is_some_and(WriteHold::holding) {
                                    cancelled = true;
                                    break;
                                }
                            }
                            part = parts.recv() => match part {
                                Some(result) => {
                                    queue_group_answer(&mut answers, answer(result)).await;
                                }
                                // The region closed the parts channel and every
                                // part behind it has been read, which is the last
                                // one.
                                None => break,
                            },
                            // The driver ran to its end. It owns the half that
                            // sends, so ending it closed the channel, and what it
                            // left buffered is read out here rather than left
                            // behind. This branch is taken at most once — it ends
                            // the loop — so a finished driver, which stays ready, is
                            // never selected over a part again.
                            _ = &mut driver => {
                                while let Some(result) = parts.recv().await {
                                    queue_group_answer(&mut answers, answer(result)).await;
                                }
                                break;
                            }
                        }
                    }
                    // A driver waited out has finished the writes it began, so this
                    // request is over either way and the worker ends with the
                    // circuit that asked for it.
                    if went {
                        cancelled = true;
                    }
                }
                // The reply is read before the call and not inside it, so
                // the borrow of `answer` — which is `Sync`-free, being a
                // boxed closure — never lives across an await.
                other => {
                    tokio::select! {
                        biased;
                        // The circuit went while the call was outstanding. The
                        // call is cancelled rather than waited out, and the
                        // worker is the only holder of the future: one held by a
                        // stalled service call would retain a task per
                        // disconnected viewer and every request queued behind
                        // it.
                        _ = gone.as_mut() => {
                            cancelled = true;
                        }
                        result = other.reply() => {
                            queue_group_answer(&mut answers, answer(result)).await;
                        }
                    }
                }
            }
            inflight.fetch_sub(1, Ordering::AcqRel);
            if cancelled {
                break;
            }
        }
        // The circuit has gone. The requests still on the queue are released
        // rather than retained, each one lowering the count it raised, so the
        // figure ends where it began and no request's answer closure outlives
        // the circuit that asked for it.
        release_queued(&mut queue, &inflight);
    });
    (engine, answers_rx)
}

/// Release every request still on the circuit's queue, lowering the count each
/// one raised as it goes, so the figure ends where it began and no request's
/// answer closure outlives the circuit that asked for it.
///
/// This is the pin's stopped engine disposing the collection its jobs are still
/// on (`JobEngine.cs` 121-124) after cancelling the token its worker waits on
/// (110-111). Q759's fifth FIX moved the first half of it ahead of the driver:
/// a create whose writes must be waited out releases what is behind it first,
/// and not when the write finishes, because the requests behind it belong to a
/// viewer who is no longer connected and the bound their admissions raised is
/// this circuit's, not the write's.
fn release_queued(queue: &mut mpsc::Receiver<GroupJob>, inflight: &AtomicUsize) {
    while queue.try_recv().is_ok() {
        inflight.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Queue one finished part for the serve loop, waiting for room when the
/// channel is full and stopping when it is gone.
///
/// Waiting and not dropping: every part of a request is a packet the pin sends,
/// and the pin's one worker runs nothing else while its client's queue is full
/// (`JobEngine.cs` 66, 182-215 drops only past 5000). A `None` — the region
/// answered something this request does not queue, a missing groups module
/// above all — queues nothing and is not a refusal.
async fn queue_group_answer(
    answers: &mut mpsc::Sender<GroupRequest>,
    request: Option<GroupRequest>,
) {
    let Some(request) = request else { return };
    // `Closed` is the serve loop having gone, which the check above the driver
    // already caught for the next request; this one part has nowhere to go.
    let _ = answers.send(request).await;
}

/// Why the region stopped a live circuit. Ordinary logout is not one of these:
/// `LogoutHandler` closes with `sendStop` false and does not send either packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CircuitStop {
    /// `CloseAgent(id, true)`: reliable `DisableSimulator` to the current peer.
    Disable,
    /// `Scene.Close`: reliable `KickUser`, then `DisableSimulator`.
    Shutdown,
    /// `IClientAPI.Kick(message)` then `CloseAgent(id, false)` (Q726): a
    /// reliable `KickUser` carrying the region's reason — `TargetIP` and
    /// `TargetPort` zero, as `Scene.Kick` writes them (LLClientView.cs
    /// 698–714) — and then the close, with no `DisableSimulator`, because
    /// `Close(false, false)` sends no packet. The estate's kick-out
    /// (`EstateModule.cs` 262) is the one reason this carries; the failure-kicks
    /// at 270 and 304 are divergences docs/found/Q726.md records and this does
    /// not reproduce.
    Kick(&'static str),
    /// `CloseAgent(id, false, token)`: `Close(false, false)` sends no packet.
    Quiet,
}

type PendingUseCircuit = Mutex<Option<(SocketAddr, Vec<u8>)>>;

/// UDP totals for the region metrics listener. Resends are also packets out.
#[derive(Debug, Default)]
pub struct UdpCounters {
    pub packets_in: AtomicU64,
    pub bytes_in: AtomicU64,
    pub packets_out: AtomicU64,
    pub bytes_out: AtomicU64,
    pub resends: AtomicU64,
    pub unacked: AtomicU64,
}

struct CountingSocket {
    inner: UdpSocket,
    udp: Mutex<Option<Arc<UdpCounters>>>,
    /// The region's frame health (Q805), the same `Arc` the frame's handle
    /// holds. This socket is the one place a datagram enters and leaves the
    /// region, so it stamps `Scene.ThreadAlive`'s two directions here for the
    /// datagrams that move: the pin stamps them from its LLUDP inbound and
    /// outbound packet threads (`LLUDPServer.cs` 1848 and 1894,
    /// `Scene.cs` 6468–6479), which cycle whether or not a viewer sends. The
    /// idle cadence beside it is [`packet_liveness`]'s, which runs while the
    /// server does. `None` while no region has attached its health, which is
    /// what a socket built without one stamps nothing.
    health: Mutex<Option<Arc<ferroan_scene::FrameHealth>>>,
    log: Mutex<Option<Arc<DatagramLog>>>,
}

impl CountingSocket {
    async fn bind(address: SocketAddr) -> io::Result<Self> {
        Ok(Self {
            inner: UdpSocket::bind(address).await?,
            udp: Mutex::new(None),
            health: Mutex::new(None),
            log: Mutex::new(None),
        })
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.inner.local_addr()
    }

    fn set_counters(&self, udp: Arc<UdpCounters>) {
        *self.udp.lock().unwrap_or_else(|poison| poison.into_inner()) = Some(udp);
    }

    fn counters(&self) -> Option<Arc<UdpCounters>> {
        self.udp
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    fn set_health(&self, health: Arc<ferroan_scene::FrameHealth>) {
        *self
            .health
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = Some(health);
    }

    fn health(&self) -> Option<Arc<ferroan_scene::FrameHealth>> {
        self.health
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    fn set_log(&self, log: Arc<DatagramLog>) {
        *self.log.lock().unwrap_or_else(|poison| poison.into_inner()) = Some(log);
    }

    fn capture(&self) -> Option<Arc<DatagramLog>> {
        self.log
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }
}

// This private boundary permits deterministic peer-error tests without
// depending on OS-specific ICMP timing. It adds no alternative transport.
trait DatagramIo: Sync {
    fn recv_from(
        &self,
        buf: &mut [u8],
    ) -> impl Future<Output = io::Result<(usize, SocketAddr)>> + Send;
    fn send_to(&self, buf: &[u8], to: SocketAddr)
    -> impl Future<Output = io::Result<usize>> + Send;
    /// A datagram already queued for this circuit. Empty unless the shared
    /// listener held a login burst before this serve started reading.
    fn try_recv_from(&self, _buf: &mut [u8]) -> io::Result<Option<(usize, SocketAddr)>> {
        Ok(None)
    }
}
impl DatagramIo for UdpSocket {
    async fn recv_from(&self, buf: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
        UdpSocket::recv_from(self, buf).await
    }
    async fn send_to(&self, buf: &[u8], to: SocketAddr) -> io::Result<usize> {
        UdpSocket::send_to(self, buf, to).await
    }
}
impl DatagramIo for CountingSocket {
    async fn recv_from(&self, buf: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
        let counters = self.counters();
        let health = self.health();
        let log = self.capture();
        let result = self.inner.recv_from(buf).await;
        if let Ok((size, _)) = &result {
            if let Some(udp) = &counters {
                udp.packets_in.fetch_add(1, Ordering::Relaxed);
                udp.bytes_in
                    .fetch_add(u64::try_from(*size).unwrap_or(u64::MAX), Ordering::Relaxed);
            }
            // `Scene.ThreadAlive(1)` (`Scene.cs` 6468–6473), the direction code
            // the datagram log below already carries as 1 (Q805).
            if let Some(health) = &health {
                health.note_incoming(ferroan_scene::clock_ms(std::time::Instant::now()));
            }
            if let Some(log) = &log {
                log.write(1, &buf[..*size]);
            }
        }
        result
    }
    async fn send_to(&self, buf: &[u8], to: SocketAddr) -> io::Result<usize> {
        let counters = self.counters();
        let health = self.health();
        let log = self.capture();
        let result = self.inner.send_to(buf, to).await;
        if let Ok(size) = &result {
            if let Some(udp) = &counters {
                udp.packets_out.fetch_add(1, Ordering::Relaxed);
                udp.bytes_out
                    .fetch_add(u64::try_from(*size).unwrap_or(u64::MAX), Ordering::Relaxed);
            }
            // `Scene.ThreadAlive(2)` (`Scene.cs` 6474–6478), the direction code
            // the datagram log below already carries as 2 (Q805).
            if let Some(health) = &health {
                health.note_outgoing(ferroan_scene::clock_ms(std::time::Instant::now()));
            }
            if let Some(log) = &log {
                log.write(2, &buf[..*size]);
            }
        }
        result
    }
}
/// Which of the task outbox's two bounds refused a message that would have
/// joined it whole. They are separate entries because they answer different
/// questions: the window's is a debt a draining viewer pays off, the outbox's
/// is a queue that grows only while the task throttle stalls.
#[derive(Clone, Copy, Debug, PartialEq)]
enum OutboxBound {
    /// The reliable window cannot carry every datagram the message leaves as.
    Window,
    /// The outbox already holds [`MAX_TASK_OUTBOX`] queued datagrams.
    Depth,
}

/// Which of a circuit's three buckets one avatar message joins, which is the
/// throttle category the pin writes it on and not the queue it arrived in.
///
/// One feed carries every packet for one viewer and the pin sorts them onto
/// categories as it writes each: the dwell reply on `Land`
/// (`LLClientView.cs` 4437-4450), a `SendAsset` header and its chunks and a
/// `SendAssetNotFound` on `Asset` (3758, 3769, 3802 and 3820), everything else
/// on `Task`. Each category is its own token bucket and its own outbox
/// (`LLUDPClient.cs` 156, 224-231), so a viewer advertising the three at
/// different rates is served at three different rates, and a packet charged to
/// the wrong one leaves at a rate nothing it configured produced. The order the
/// circuit drains them in is the pin's: `DequeueOutgoing` walks the outboxes in
/// ascending category number (528-540, "queues with a lower
/// `ThrottleOutPacketType` number will see their packet get sent first"), so
/// `Asset` — 6 against the task outbox's 4 — is last.
///
/// The pin's `Asset` bucket carries more than the transfer family.
/// `CreateUpdate`, `BulkUpdate`, `Descendents`, `RemoveInventoryItem`,
/// `InitiateDownload`, `RequestXfer`, `XferConfirm` and `XferAbort` are written
/// on it too, and each of those stays on the task outbox here as its own
/// recorded deviation (docs/found/Q213.md, docs/found/Q683.md,
/// docs/found/Q737.md, docs/found/Q738.md). Two further writes land there on
/// packets this circuit does not encode at all — `FetchInventoryReply` (2685)
/// and `AssetUploadComplete` (6044). `Xfer` is the ninth and the only
/// conditional one: the pin picks its category on `isTaskInventory` (3037), and
/// the one caller Ferroan ports passes `true` from `XferDownLoad` (424), so it
/// belongs on the task outbox here whatever this enum says.
/// [`AvatarBucket::Asset`] is the transfer family's, and moving the others is a
/// change to those rows and not to this one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AvatarBucket {
    /// `pending_land`, on the LAND category.
    Land,
    /// `pending_asset`, on the ASSET category.
    Asset,
    /// `pending_task`, on the TASK category.
    Task,
}

impl AvatarBucket {
    /// The three buckets in the order the pin inspects its outboxes, which is
    /// the order the circuit walks them: the serving loop asks the feed for each
    /// in turn and the retry loop gives each held head back in turn, so a task
    /// packet is served before a land reply and a land reply before an asset
    /// chunk, exactly as `DequeueOutgoing` picks them (`LLUDPClient.cs`
    /// 528-540).
    pub(crate) const ALL: [Self; 3] = [Self::Task, Self::Land, Self::Asset];

    /// The feed's own queue this bucket's packets come from. The two enums are
    /// the pin's three categories wearing one name each on either side of the
    /// boundary: the feed classifies the region's packet and this classifies the
    /// circuit's, and [`Self::of`] and `ferroan_scene::PacketCategory::of` are
    /// the same three arms over the same three pin lines.
    pub(crate) fn category(self) -> ferroan_scene::PacketCategory {
        match self {
            Self::Task => ferroan_scene::PacketCategory::Task,
            Self::Land => ferroan_scene::PacketCategory::Land,
            Self::Asset => ferroan_scene::PacketCategory::Asset,
        }
    }
}
/// The bucket one feed packet joins, which is the throttle category the pin
/// writes it on and not the queue it arrived in.
///
/// Three of the feed's variants are answered by the region rather than
/// broadcast, and the pin gives each its own category: the dwell reply on
/// `Land` (`LLClientView.cs` 4437-4450) and the two the transfer family
/// sends — `SendAsset`'s header and each of its chunks, and
/// `SendAssetNotFound` — on `Asset` (3758, 3769, 3802 and 3820). Everything
/// else joins the task outbox, including the packets whose own pin category
/// is `Asset` and whose deviation to that is recorded separately
/// ([`AvatarBucket`]).
///
/// A free function and not a method on [`State`] because the rigs in
/// `circuit_tests.rs` classify the packets they push with it: a rig that queues
/// by category has to name the category, and one that could not ask would
/// order its own queue by a rule the circuit does not follow.
pub(crate) fn avatar_bucket(packet: &AvatarPacket) -> AvatarBucket {
    match packet {
        AvatarPacket::ParcelDwellReply(_) => AvatarBucket::Land,
        AvatarPacket::TransferInfo(_) | AvatarPacket::TransferPacket(_) => AvatarBucket::Asset,
        _ => AvatarBucket::Task,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Coding {
    Plain,
    Zero,
    Preencoded,
}

#[derive(Clone)]
struct Payload {
    bytes: Vec<u8>,
    coding: Coding,
    /// False for the packets C# sends unreliable: a task packet,
    /// `CoarseLocationUpdate` and `SimStats`. The wind `LayerData` is
    /// reliable: the pin constructs it with a header that carries
    /// `Reliable = true` and never clears that bit.
    reliable: bool,
}

/// The datagrams one message becomes on the send path (Q884).
/// `LLUDPServer.SendPacket` packs a packet with variable blocks above its
/// trigger and sends every `Packet.ToBytesMultiple` datagram through
/// `SendPacketData` on its own — zero coding read out of that datagram's own
/// flags byte, its own `OutgoingPacket` carrying the resend method the
/// reliable bit installs, its own place in the client's outgoing queue
/// (`LLUDPServer.cs` 691-706 and 763-830) — so the circuit counts each one on
/// its own too: its own sequence, its own throttle charge and its own slot in
/// the reliable window. One message carries one flags byte, which is why
/// [`Payloads::set_coding`] and [`Payloads::set_reliable`] write every
/// datagram the same way.
#[derive(Clone)]
struct Payloads(Vec<Payload>);

impl Payloads {
    /// The coding every datagram takes.
    fn set_coding(self, coding: Coding) -> Self {
        Self(
            self.0
                .into_iter()
                .map(|mut payload| {
                    payload.coding = coding;
                    payload
                })
                .collect(),
        )
    }

    /// The reliable flag every datagram takes.
    fn set_reliable(self, reliable: bool) -> Self {
        Self(
            self.0
                .into_iter()
                .map(|mut payload| {
                    payload.reliable = reliable;
                    payload
                })
                .collect(),
        )
    }

    /// The one datagram a message the pin does not split becomes, and `None`
    /// for one it splits, so a slot holding a single datagram never drops the
    /// rest of a message silently. [`ferroan_protocol::Msg`] answers the
    /// default single datagram for a message with no variable block, which is
    /// every `LayerData` the wind slot holds.
    fn into_single(self) -> Option<Payload> {
        let mut payloads = self.0.into_iter();
        let first = payloads.next()?;
        payloads.next().is_none().then_some(first)
    }
}

impl IntoIterator for Payloads {
    type Item = Payload;
    type IntoIter = std::vec::IntoIter<Payload>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}
/// Distinct `ObjectImage` local ids remembered on one circuit.
/// C# `objImageSeqs` is unbounded. This matches `region.objects`.
const MAX_IMAGE_SEQUENCES: usize = 100_000;

/// `objImageSeqs` in `HandleObjectImage`. A packet sequence that is not
/// greater than the last one for that local id is ignored. The map clears
/// when 30 seconds have passed since the last image packet. A new local id
/// past [`MAX_IMAGE_SEQUENCES`] is refused.
#[derive(Clone)]
struct ImageSequences {
    last: HashMap<u32, u32>,
    reset_ms: u32,
    origin: Instant,
}

impl Default for ImageSequences {
    fn default() -> Self {
        Self {
            last: HashMap::new(),
            reset_ms: 0,
            origin: Instant::now(),
        }
    }
}

impl ImageSequences {
    fn now_ms(&self) -> u32 {
        u32::try_from(self.origin.elapsed().as_millis()).unwrap_or(u32::MAX)
    }

    fn accept(&mut self, now_ms: u32, local_id: u32, sequence: u32) -> bool {
        // `lastobjImageSeqsMS` moves on every image packet. The map clears
        // only after 30 seconds with none, not 30 seconds after the first.
        if self.reset_ms == 0 || now_ms.wrapping_sub(self.reset_ms) > 30_000 {
            self.last.clear();
        }
        self.reset_ms = if now_ms == 0 { 1 } else { now_ms };
        if self
            .last
            .get(&local_id)
            .is_some_and(|previous| sequence <= *previous)
        {
            return false;
        }
        if !self.last.contains_key(&local_id) && self.last.len() >= MAX_IMAGE_SEQUENCES {
            ferroan_diag::refuse(
                ferroan_diag::UDP_IMAGE_SEQUENCES,
                Kind::Hard,
                MAX_IMAGE_SEQUENCES as u64,
                self.last.len() as u64 + 1,
                "object-image",
            );
            return false;
        }
        self.last.insert(local_id, sequence);
        true
    }
}

/// The tail of one `MapBlockRequest`'s reply set the land bucket had no room
/// for, held in the order the region's worker wrote it, with the alerts
/// `MapSearchModule` sends after the blocks (`udp.map-hold`).
///
/// One request's set and never a queue of sets: `drain_map_blocks` takes
/// another only once this one has gone whole, so a request's replies reach the
/// viewer in the order `WorldMapModule.cs` 1095-1105 wrote them and no set is
/// passed by another's. Its size is the grid read's own bound and not a cap of
/// this hold's — `http.xml-chars` admits at most 82,644 rows and so 8,264
/// replies, which [D183](../../../docs/DECISIONS.md) measured — and the sets
/// behind it wait in the worker's channel under `region.map-block-replies`.
/// The hold is circuit-side for the reason [`State::held_avatar`] gives: the
/// worker hands a set over for good and cannot put it back.
struct HeldMap {
    agent: Uuid,
    messages: VecDeque<MapBlockReply>,
    alerts: Vec<MapSearchAlert>,
    /// Whether this hold has reported `udp.map-hold` already. One episode and
    /// not a new one per frame the tail stays held, the shape
    /// [`State::held_avatar`] follows.
    reported: bool,
}

/// One (366) answer the task outbox has not taken whole: the rows still waiting,
/// the three ids every block echoes, the length `LLClientView.cs` 11950 read once
/// and wrote into every block's `MemberCount` at 11967, and whether the hold has
/// reported `udp.group-member-hold` already (Q762).
///
/// The rows are held unencoded and drained as the pass cuts them, so a list
/// waiting behind a full outbox has spent no encoding for the blocks it has not
/// earned yet and what the hold holds shrinks as the list leaves — the shape
/// [`HeldMap`] follows, which holds a `VecDeque` of `MapBlockReply` and encodes
/// each in [`State::admit_map_reply`]. Draining is also what makes
/// [`MAX_MEMBER_HELD_ROWS`] count rows the circuit has not committed rather than
/// rows it has: a list that has nearly gone stops holding the bound the next
/// list needs.
struct HeldMembers {
    agent_id: Uuid,
    group: Uuid,
    request_id: Uuid,
    total: i32,
    rows: VecDeque<SceneGroupMember>,
    /// Whether this list has reported the hold already. One episode and not a
    /// new one per pass the tail stays held, the shape [`HeldMap::reported`] and
    /// [`State::held_avatar`] follow.
    reported: bool,
}

/// One block cut off the head member list: the datagrams it encoded to, and the
/// rows it carries, which is what the hold drains once the outbox has taken it.
struct MemberBlock {
    payloads: Payloads,
    rows: usize,
}

/// What [`State::cut_next_member_block`] found on the head list.
enum MemberCut {
    /// No list is held, or the head one has no rows left.
    Empty,
    /// The block, encoded, with the rows it carries.
    Block(MemberBlock),
    /// The block could not be encoded at all, so its rows are cut past with the
    /// readout `encode_payload` already reported, and the rows are how many.
    Lost(usize),
}

/// One whole avatar message of one throttle category that the reliable window
/// had no room for, and the outbox it joins when it has (`udp.avatar-hold`).
///
/// One per category in [`State::held_avatar`], never a queue: the bound is the
/// message, and a category whose slot is occupied takes nothing more until the
/// slots come back and the held reply has gone.
struct HeldAvatar {
    bucket: AvatarBucket,
    payloads: Payloads,
}

struct State {
    sequence: SequenceCounter,
    peer: Option<SocketAddr>,
    unacked: ReliableWindow<Payload>,
    recent: RecentSequences,
    pending_acks: VecDeque<u32>,
    ack_at: Instant,
    bytes_since_ack: usize,
    handshake: HandshakeConfig,
    arrival: ArrivalConfig,
    arrived: bool,
    root_arrival: Option<oneshot::Sender<RootArrival>>,
    connection_opened: Option<oneshot::Sender<()>>,
    arrival_completion: Option<oneshot::Receiver<()>>,
    timing: CircuitTiming,
    rto: Duration,
    resend_at: Instant,
    ping_at: Instant,
    ping_sequence: u8,
    last_ping: Option<Instant>,
    ping_ms: u32,
    last_received: Instant,
    /// Last numeric-minimum unacked sequence. C# does not clear this when the
    /// window becomes empty, so a later ping still reports it.
    last_oldest: u32,
    paused: bool,
    udp: Option<Arc<UdpCounters>>,
    /// This circuit's last addition to the shared unacked gauge.
    published_unacked: u64,
    /// Land packets waiting for the land bucket and a free reliable slot:
    /// `ParcelOverlay`, arrival `LayerData` and `MapBlockReply`. A 256 metre
    /// map is 256 packets, and `AgentMovementComplete` already occupies one,
    /// so the burst does not fit in `udp.unacked`.
    pending_land: VecDeque<Payload>,
    /// Overlay chunks for an eligible land pass. Cloned onto `pending_land`.
    staged_overlay: Vec<Payload>,
    /// Terrain patches for an eligible land pass, after the overlay.
    staged_land: Vec<Payload>,
    /// The wind `LayerData` waiting for the wind bucket and a free reliable
    /// slot, then sent reliable and zero-coded like the pin's.
    ///
    /// One slot, holding the newest: a newer update replaces the packet still
    /// waiting. The pin queues every update on the Wind throttle instead
    /// (`LLClientView.cs` 1948), so keeping only the newest is a Ferroan
    /// choice — wind is a state broadcast, a superseded update carries nothing
    /// the viewer still needs, and a packet that has already left is retried
    /// from the reliable window until the viewer acknowledges it
    /// (docs/found/Q570.md).
    pending_wind: Option<Payload>,
    /// Avatar terse updates and `TeleportLocal`. `f6cc9597ad` puts the teleport
    /// on this queue, behind terse updates already built, so a moving avatar
    /// cannot snap back to the pre-teleport position.
    pending_task: VecDeque<Payload>,
    /// A transfer answer waiting for the asset bucket and a free reliable slot:
    /// `SendAsset`'s header, its chunks and `SendAssetNotFound`. The pin writes
    /// all three on `ThrottleOutPacketType.Asset` (`LLClientView.cs` 3758, 3769,
    /// 3802 and 3820), a category of its own beside the task outbox's, so a
    /// viewer that advertises the two at different rates is served the answer at
    /// the asset rate and not at the task one (Q939).
    ///
    /// Bounded by the reliable window exactly as [`Self::pending_task`] is:
    /// [`Self::asset_room`] is the subtraction [`Self::take_avatar_packets`]
    /// admits a message against, so nothing joins it past `MAX_UNACKED` and no
    /// bound of its own is needed. The feed's `region.avatar-packets` bounds
    /// what has not arrived here yet.
    pending_asset: VecDeque<Payload>,
    /// One whole avatar message **per throttle category** waiting for the
    /// reliable slots its bucket needs, with the bucket it belongs on
    /// (`udp.avatar-hold`), indexed by `ferroan_scene::PacketCategory::slot`.
    ///
    /// A split reply leaves only when every one of its datagrams fits, so the
    /// first reply that does not fit waits here while the messages behind it in
    /// **its own category** stay in the region's feed. Holding one message and
    /// not a queue is what keeps this bounded, and it is why the held reply
    /// leaves before anything the region sends next on that category: a head
    /// that is passed by its own successor would deliver the estate's ids after
    /// the update that already replaced them. The feed cannot put the packet
    /// back — `EntityUpdates::take_avatar_packets_on` takes `&self` and hands
    /// the packet over for good — so the hold is circuit-side
    /// (docs/found/Q884.md).
    ///
    /// One slot per category and not one for the circuit. A single slot made an
    /// asset bucket's held chunk stop admission from the whole feed, so a
    /// health update queued behind a transfer answer larger than the window
    /// never left although the task outbox had credit and nothing was
    /// unacknowledged (Q939).
    held_avatar: [Option<HeldAvatar>; ferroan_scene::PacketCategory::ALL.len()],
    /// The map replies of one request that the land bucket could not carry,
    /// waiting for the slots the acknowledgements free (`udp.map-hold`).
    ///
    /// A 51 × 51 rectangle is 2,601 regions and 261 `SendMapBlock` calls
    /// (`WorldMapModule.cs` 1095-1105), so one request's replies outnumber the
    /// window's 256 datagrams however empty the window starts. Refusing the
    /// tail whole lost the last 41 regions of that rectangle with the bound
    /// holding, because the acknowledgement that later freed the room freed it
    /// for nothing; the tail waits here instead and leaves as the slots come
    /// back, in the order the worker wrote it.
    held_map: Option<HeldMap>,
    /// Region-handle replies the land bucket could not carry, waiting for the
    /// slots the acknowledgements free (`udp.land-reply-hold`).
    ///
    /// The reply to a `RegionHandleRequest` (309) is written on the Land
    /// category (`LLClientView.cs` 3833 at Pin10 `7dbaf74dd6`) and queued there
    /// (`LLUDPClient.cs` 520), so it joins `pending_land` and leaves on the ack
    /// gate. A reply that does not fit waits here in the order the seat
    /// answered it: unlike the map tail it has no later pass that will ask for
    /// it again, and the viewer's landmark list is waiting on it.
    held_land: VecDeque<Payloads>,
    /// The (366) answers the task outbox has not taken whole, oldest first, with
    /// their rows unencoded (`udp.group-member-hold`, Q762).
    ///
    /// A member list leaves as blocks of 25 and the pin loses none of them
    /// however long it is, because the count every block advertises is the whole
    /// list's (`LLClientView.cs` 11950, 11967) and `EnqueueOutgoing` bounds
    /// nothing (`LLUDPClient.cs` 156, 513-528). The outbox is bounded here, so
    /// the tail waits instead of being dropped and leaves as
    /// [`State::drain_task`] empties it, in the order the handler wrote it. The
    /// queue's own bound is the sum of its rows and not its length:
    /// [`MAX_MEMBER_HELD_ROWS`].
    held_members: VecDeque<HeldMembers>,
    /// Unsent TeleportLocal replies in the Task FIFO.
    pending_teleports: usize,
    /// Accepted logins acquire their chat queue only once the viewer connects.
    pending_chat: Option<(RegionChat, String)>,
    chat: Option<ChatSeat>,
    /// The region's server-teleport hub (Q482c). The serve seats the agent on
    /// it once the viewer connects, the way [`Self::pending_chat`] seats chat.
    pending_hub: Option<ServerTeleportHub>,
    /// The agent's server-teleport seat, held for the serve. Its guard removes
    /// the registration when the serve ends, as a chat seat's does.
    teleport_seat: Option<ServerTeleportSeat>,
    /// The region's home read for `ServerTeleport::Home` (Q482c). Absent in
    /// tests and on a circuit the region has not armed.
    home_source: Option<Arc<dyn HomeSource>>,
    /// Home reads running now for this circuit, against [`MAX_HOME_READS`].
    /// The loop takes the slot before it spawns the read; the read's task
    /// frees it when the task ends, on every path.
    home_reads: Arc<AtomicUsize>,
    /// The region's region-by-name read for `ServerTeleport::RegionName`
    /// (Q511). Absent in tests and on a circuit the region has not armed.
    name_source: Option<Arc<dyn TeleportNameSource>>,
    /// Name reads running now for this circuit, against [`MAX_NAME_READS`],
    /// on the same slot-and-task shape as [`Self::home_reads`].
    name_reads: Arc<AtomicUsize>,
    /// The region's region-by-uuid read for `ServerTeleport::Landmark`
    /// (Q482e). Absent in tests and on a circuit the region has not armed.
    landmark_source: Option<Arc<dyn LandmarkRegionSource>>,
    /// Landmark reads running now for this circuit, against
    /// [`MAX_LANDMARK_READS`], on the same slot-and-task shape as
    /// [`Self::name_reads`].
    landmark_reads: Arc<AtomicUsize>,
    /// The region's landmark-asset read for a `TeleportLandmarkRequest` (Q916).
    /// Absent in tests and on a circuit the region has not armed.
    landmark_asset_source: Option<Arc<dyn LandmarkAssetSource>>,
    /// Landmark asset reads running now for this circuit, against
    /// [`MAX_LANDMARK_ASSET_READS`], on the same slot-and-task shape as
    /// [`Self::landmark_reads`].
    landmark_asset_reads: Arc<AtomicUsize>,
    /// The region's region-handle read for a `RegionHandleRequest` (Q916).
    /// Absent in tests and on a circuit the region has not armed.
    region_handle_source: Option<Arc<dyn RegionHandleSource>>,
    /// Region-handle reads running now for this circuit, against
    /// [`MAX_REGION_HANDLE_READS`], on the same slot-and-task shape as
    /// [`Self::landmark_reads`].
    region_handle_reads: Arc<AtomicUsize>,
    /// Ferroan's mark that this circuit is running a source hop: raised on the
    /// viewer's request, cleared when that task settles. The pin keeps two
    /// windows apart and this one covers the wider, `EntityTransferModule`
    /// 894's transfer state machine, which is raised when the request is made
    /// and reset in the `finally` at 918; the presence pair the
    /// `GroupMemberData` cap reads is the narrower word and is published at the
    /// pinned transition by [`Self::apply_hop`] instead (Q762).
    in_transit: bool,
    /// `ScenePresence.IsInTransit` itself — the presence half of the pair, and
    /// the only one of the two a forwarded `AgentUpdate` may carry. Raised here
    /// and nowhere else but [`Self::apply_hop`], at the pinned transition
    /// (`EntityTransferModule.cs` 1007) beside [`Self::in_local_transit`], and
    /// cleared at the settle (1103) however the transfer ended.
    ///
    /// The frame writes the word an `AgentUpdate` carries onto the presence on
    /// every update it forwards (`frame/inbound.rs`, `Body::apply`'s caller), so
    /// sampling [`Self::in_transit`] here put the presence into
    /// `IsInTransit && !IsInLocalTransit` — a pair the pin's movement path never
    /// produces, because 795-815 returns on a destination-lookup miss without
    /// touching either flag and 1006-1007 raises both together — and the
    /// `GroupMemberData` cap's guard at `BunchOfCaps.cs` 2188-2189 then refused
    /// a member request for as long as an offline destination's lookup was
    /// pending (Q762).
    presence_in_transit: bool,
    /// `ScenePresence.IsInLocalTransit` for the hop this circuit is running,
    /// sent by the region code with the start at the pinned transition
    /// (`EntityTransferModule.cs` 1006, `reg` being the destination base region
    /// `GetTeleportDestinationRegion` resolved at 793) and held so the settle
    /// posts the same word the pin's settle leaves in place: the pin's settle
    /// paths write `IsInTransit = false` and nothing else, so the local word
    /// outlives the crossing here as it does there. `true` before any hop,
    /// matching the presence's constructor (1206), where `IsInTransit` starts
    /// `false`. Q762.
    in_local_transit: bool,
    /// A far hop asked this circuit to stop without a viewer kick.
    leave: bool,
    /// Agent the in-flight hop belongs to. Failure packets use this id.
    hop_agent: Uuid,
    source_hop: Option<SourceHop>,
    hop_tx: Option<mpsc::Sender<HopCommand>>,
    /// Taken by the serve loop. Unit tests leave it here and `maintain` drains it.
    hop_rx: Option<mpsc::Receiver<HopCommand>>,
    /// Child update shared with the simulation service. Absent when this
    /// circuit cannot accept a return.
    return_slot: Option<crate::return_hop::ReturnSlot>,
    /// Login pose owner. Absent in tests and on a circuit the region has not armed.
    login_scene: Option<LoginScene>,
    /// The frame thread's live outfit map (Q917 FIX 1), the same map the scene
    /// holds and the region's `TerrainFrame` hands out. The four-second
    /// wearables reply reads it, because the pin reads the presence's current
    /// wearables when the delay expires (`AvatarFactoryModule.cs` 1275-1288) and
    /// this circuit never sees the `Scene`. The default window is empty, which
    /// is a circuit the region has not armed: the reply then sends the seated
    /// snapshot, as it does today.
    outfit: OutfitWindow,
    /// Whether the region has a groups module registered: the 207 deed packet
    /// is dropped without one (`LLClientView.cs` 12126-12133). False on a
    /// circuit the region has not armed, as the shipped unregistered module
    /// is.
    groups_module: bool,
    /// Whether the region loaded `PresenceModule`, the shared module that
    /// registers `requestonlinenotification` (`PresenceModule.cs` 113). False
    /// only when `[Modules] Setup_PresenceModule` says `disabled`
    /// (`RegionModulesControllerPlugin.cs` 259-266), which leaves the method
    /// unregistered and `HandleGenericMessage` returning at 8985-8986 before it
    /// reads the packet: no service call and no notice. True on a circuit the
    /// region has not armed, as the pin's stock region is.
    presence_module: bool,
    /// The region's caps registry, which holds every served agent's event
    /// queue: the `AgentGroupDataUpdate` event the membership rows leave as
    /// (`LLClientView.cs` 4221-4225) when the viewing agent's queue is open.
    /// Absent on a circuit the region has not given one, which is the pin's
    /// null `IEventQueue` and the path that still sends the 389.
    caps: Option<CapsRegistry>,
    /// The circuit's 386 bridges: the channel a finished answer returns on
    /// and the in-flight count. Created with the login scene in the serve
    /// loop; absent in unit tests that do not drive the bridge.
    group: Option<GroupUpdates>,
    /// The circuit's group request bridges (Q758): the 368 activate, the 237
    /// name lookup, the 375 title list and the 351 profile. Created with the
    /// login scene in the serve loop, beside [`Self::group`], and absent in the
    /// unit tests that do not drive them.
    group_requests: Option<GroupRequests>,
    /// The circuit's avatar-properties bridges (Q885): the viewer's (169) for a
    /// bot. Created with the login scene in the serve loop, beside
    /// [`Self::group_requests`], and absent in the unit tests that do not drive
    /// them.
    avatar_properties: Option<AvatarPropertiesBridges>,
    /// The circuit's `m_asyncPacketProcess` engine (Q860, over Q862's bridge):
    /// the one queue every generic-message method goes on, with the one worker
    /// that drains it started beside it when the login scene arms the circuit.
    /// Q862's presence method, Q860's four reads and Q861's four writes are one
    /// queue here as they are one dictionary and one engine at the pin, so a later
    /// presence request cannot overtake an earlier profile read and a profile
    /// write cannot overtake one either. Created with the login scene in
    /// the serve loop, beside [`Self::group_requests`], and absent in the unit
    /// tests that do not drive them.
    async_engine: Option<AsyncEngine>,
    /// `LLClientView.lastGroupProfileRequestID` and `lastGroupProfileRequestTS`
    /// (11878-11879), the pair behind the 351's ten-second rule. The pin
    /// initialises both when the client view is built — the id to `UUID.Zero`
    /// and the stamp to that instant — so a first request for the zero id
    /// inside ten seconds of the circuit's birth is suppressed there too, and
    /// this starts the same way.
    last_group_profile_request: (Uuid, Instant),
    /// The latest `SetAlwaysRun` the frame has not taken yet, for this agent.
    /// Sent again before the next `AgentUpdate` and on each maintenance pass.
    always_run: Option<(Uuid, bool)>,
    /// The latest `AgentUpdate` the frame has not taken yet. It waits behind
    /// a refused `SetAlwaysRun`, so it is never applied with the old value, and
    /// its crossing word is read off this circuit when it posts and not when the
    /// packet arrived, so an update held across a hop never carries the word
    /// from before it. The word it carries is the presence's
    /// ([`Self::presence_in_transit`]) and not the circuit's wider mark, because
    /// the frame writes it onto the presence (Q762). An update that *arrived*
    /// during a hop never enters this hold at all: [`Self::forward_agent_update`]
    /// drops it where the pin drops it, at receipt (Q511c).
    pending_update: Option<(Uuid, AgentMotionUpdate)>,
    /// The latest crossing state the frame has not taken yet, raised at the
    /// pinned transition and cleared when the hop settles (Q511c, Q762). Only
    /// the newest is worth keeping, as with [`Self::always_run`] and
    /// [`Self::pending_update`], and
    /// it is posted behind any update the circuit is still holding, so the
    /// region's own transition is the later of the two; the held update carries
    /// [`Self::presence_in_transit`] when it drains, so the two cannot disagree,
    /// and not [`Self::in_local_transit`], which no packet carries (Q762).
    pending_transit: Option<(Uuid, bool, bool)>,
    /// The latest session active-group cache write the frame has not taken yet,
    /// held beside the (387) it travels with (Q762).
    /// `LLClientView.SendAgentDataUpdate` 3164-3168 writes `m_activeGroupID`
    /// *before* it builds the packet, so the two cannot disagree in the pin.
    /// Here the write is a post to a queue that can be full, and a one-shot post
    /// that dropped its refusal left the viewer holding a group the
    /// `GroupMemberData` cap's zero-id fallback at `BunchOfCaps.cs` 2210 would
    /// never read back. Only the newest is worth keeping, as with
    /// [`Self::always_run`] and [`Self::pending_update`]: a second (387) for the
    /// same agent replaces the first, so what stands here is always the latest
    /// group the frame has not taken.
    pending_active_group: Option<(Uuid, Uuid)>,
    /// The latest `AgentSetAppearance` the frame has not taken yet. A viewer
    /// sends it once per bake and does not resend, so a refused post would
    /// lose the look until the next outfit change; only the newest is worth
    /// keeping, as with [`Self::always_run`] and [`Self::pending_update`].
    pending_set_appearance: Option<(Uuid, ferroan_scene::set_appearance::SetAppearanceInput)>,
    /// The `AgentIsNowWearing` rows the frame has not taken yet (Q917). A viewer
    /// sends the list once per outfit change and does not resend, so a refused
    /// post must not lose the change until the next one — and unlike
    /// [`Self::pending_set_appearance`], whose newest packet is the whole of the
    /// look, this hold keeps every change made while the frame refuses, one layer
    /// per slot and the newest packet last, through `hold_together` in
    /// `circuit_now_wearing.rs`. So the rows are not bounded by the datagram the
    /// packet arrived in alone: `SLOTS * 5 + 255`, the 256-slot space at the
    /// five-item layer cap plus one datagram's worth of count-byte rows, is the
    /// bound that module gives, and the hold refuses, truncates, drops and
    /// delays nothing, so no limit id is tied to it.
    pending_now_wearing: Option<(Uuid, Vec<ferroan_scene::now_wearing::Wearing>)>,
    /// Refused `AgentAnimation` posts, oldest first. A start and the stop
    /// after it both stay: only the latest motion post is worth keeping.
    pending_animations: VecDeque<(Uuid, Vec<(Uuid, bool)>)>,
    /// A child `CompleteAgentMovement` is waiting for `UpdateAgent`.
    return_wait: bool,
    /// This demotion already started a promotion. Cleared once the agent is root.
    return_started: bool,
    /// The presence this circuit seated has had the session's cached active
    /// group resolved, and so owes no initialize from this circuit again.
    ///
    /// The pin resolves that word in the presence constructor and nowhere else.
    /// `ControllingClient.RefreshGroupMembership` runs at the tail of
    /// `ScenePresence.cs` 1253, once per presence object, and `CopyFrom` writes
    /// the transferred group over it afterward at 5466-5472 under the
    /// `ActiveGroupTitle != null` gate at 5462 — the later of the two winning
    /// where the gate runs at all. A teleport fills no title:
    /// `DoTeleportInternal` copies with `isCrossUpdate` false at
    /// `EntityTransferModule.cs` 1168 and 1397 against
    /// `CrossAgentIntoNewRegionMain`'s `CopyTo(cAgent, true)` at 2032, so 5289
    /// writes none of the three fields and 5462 never runs. A presence that
    /// already exists therefore has neither write run again, and the crossing's
    /// group is what the cap's zero-id fallback (`BunchOfCaps.cs` 2208-2213)
    /// reads after a later teleport on the same circuit.
    ///
    /// Ferroan's frame seats the same way: `Request::Arrive` and
    /// `Request::Complete` both take `presences.entry(agent).or_insert_with`, so
    /// the record an initialize lands on is made once and every later arrival on
    /// the circuit reuses it, and a presence is removed only where the agent
    /// leaves and the circuit ends with it. Two writers set this, in the pin's
    /// order of precedence: [`Self::finish_return`] when a crossing's restore
    /// actually landed, and [`Self::send_arrival`] when it posts the initialize
    /// itself. Both are needed, because a destination circuit whose crossing was
    /// stored before its first arrival takes the restore's precedence, and one
    /// that arrived as root first takes the initialize's once-only rule. A zero
    /// group posts nothing and sets nothing: the presence the frame built already
    /// holds zero, and a later arrival would post zero and change nothing either
    /// (Q762).
    active_group_resolved: bool,
    /// Scene parent plus this circuit's category buckets.
    throttle: ThrottleShare,
    throttle_clock: ThrottleClock,
    /// The region's viewer-address board, published on `UseCircuitCode` so the
    /// scene can read this viewer's circuit address back (Q374a). Absent in unit
    /// tests that do not drive a login scene.
    peers: Option<Arc<ViewerPeerBoard>>,
    /// The lease removing this serve's published address when the serve ends, so
    /// a logout clears the address the way the pin's `ControllingClient` goes
    /// null with the presence.
    viewer_peer_lease: Option<ViewerPeerLease>,
    /// Entity updates the region queues for this viewer.
    feed: Option<EntityFeed>,
    /// `m_nextOnQueueEmpty`: the feed is asked again from this instant.
    queue_empty_at: Instant,
    /// A `RegionHandshakeReply` the frame has not taken yet, with its flags.
    handshake_reply: Option<(Uuid, u32)>,
    /// `UUIDNameRequest` answers. Absent when the region has no name lookup.
    names: Option<CircuitNames>,
    /// `MapBlockRequest` answers. Absent when the region has no world map.
    map_blocks: Option<CircuitWorldMap>,
    /// `HandlerDeRezObject`'s multi-packet collection, keyed by TransactionID.
    derez: HashMap<Uuid, DeRezCollect>,
    /// `HandleObjectImage`'s per-local-id sequence, cleared after 30 seconds.
    image_seq: ImageSequences,
    /// Wearables and wearable cache for this viewer. Seated on `UseCircuitCode`.
    /// A far hop clears it. Closing the circuit clears it.
    bake: Option<crate::viewer_bakes::BakeSnapshot>,
    /// Agent and session named by the wearables reply.
    viewer_agent: Uuid,
    viewer_session: Uuid,
    /// One `Client_OnRequestWearables` fire per request, oldest first.
    wearables_due: VecDeque<Instant>,
}
impl State {
    #[cfg(test)]
    fn new(handshake: HandshakeConfig, arrival: ArrivalConfig) -> Self {
        Self::with_timing(handshake, arrival, CircuitTiming::default())
    }
    #[cfg(test)]
    fn with_timing(
        handshake: HandshakeConfig,
        arrival: ArrivalConfig,
        timing: CircuitTiming,
    ) -> Self {
        Self::with_scene(handshake, arrival, timing, SceneThrottle::stock())
            .expect("test land layers encode")
    }

    fn with_scene(
        handshake: HandshakeConfig,
        mut arrival: ArrivalConfig,
        timing: CircuitTiming,
        scene: Arc<SceneThrottle>,
    ) -> Result<Self, CircuitError> {
        let now = Instant::now();
        let throttle_clock = ThrottleClock::start();
        let client_max = scene.client_max();
        let throttle = ThrottleShare::open(scene, client_max, throttle_clock.now_secs());
        // Held until CompleteMovement or SendInitialData. UseCircuitCode must
        // not drain terrain ahead of the overlay.
        let mut staged_land = Vec::with_capacity(arrival.land.len());
        for layer in std::mem::take(&mut arrival.land) {
            let mut message = LayerData::default();
            message.layer_id.type_ = layer.kind;
            message.layer_data.data = layer.data;
            staged_land.extend(encode_payload(&message)?);
        }
        let mut staged_overlay = Vec::with_capacity(arrival.overlay.len());
        for chunk in std::mem::take(&mut arrival.overlay) {
            let mut message = ParcelOverlay::default();
            message.parcel_data.sequence_id = chunk.sequence_id;
            message.parcel_data.data = chunk.data;
            staged_overlay.extend(encode_payload(&message)?);
        }
        let source_hop = arrival.source_hop.clone();
        let return_slot = arrival.return_slot.clone();
        let feed = arrival.updates.take();
        let (hop_tx, hop_rx) = if source_hop.is_some() {
            let (tx, rx) = mpsc::channel(8);
            (Some(tx), Some(rx))
        } else {
            (None, None)
        };
        Ok(Self {
            sequence: SequenceCounter::default(),
            peer: None,
            unacked: ReliableWindow::default(),
            recent: RecentSequences::default(),
            pending_acks: VecDeque::new(),
            ack_at: now + ACK_INTERVAL,
            bytes_since_ack: 0,
            handshake,
            arrival,
            arrived: false,
            root_arrival: None,
            connection_opened: None,
            arrival_completion: None,
            peers: None,
            viewer_peer_lease: None,
            timing,
            rto: timing.default_rto,
            resend_at: now + RESEND_INTERVAL,
            ping_at: now + PING_INTERVAL,
            ping_sequence: 0,
            last_ping: None,
            ping_ms: 20,
            last_received: now,
            last_oldest: 0,
            paused: false,
            udp: None,
            published_unacked: 0,
            pending_land: VecDeque::new(),
            pending_wind: None,
            staged_overlay,
            staged_land,
            pending_task: VecDeque::new(),
            pending_asset: VecDeque::new(),
            held_avatar: [None, None, None],
            held_map: None,
            held_land: VecDeque::new(),
            held_members: VecDeque::new(),
            pending_teleports: 0,
            pending_chat: None,
            chat: None,
            pending_hub: None,
            teleport_seat: None,
            home_source: None,
            home_reads: Arc::new(AtomicUsize::new(0)),
            name_source: None,
            name_reads: Arc::new(AtomicUsize::new(0)),
            landmark_source: None,
            landmark_reads: Arc::new(AtomicUsize::new(0)),
            landmark_asset_source: None,
            landmark_asset_reads: Arc::new(AtomicUsize::new(0)),
            region_handle_source: None,
            region_handle_reads: Arc::new(AtomicUsize::new(0)),
            in_transit: false,
            // 1112's `m_inTransit` carries no initialiser, so a fresh presence
            // starts at `false` and the pair the cap reads starts unraised
            // here as it does there (Q762).
            presence_in_transit: false,
            in_local_transit: true,
            leave: false,
            hop_agent: Uuid::nil(),
            source_hop,
            hop_tx,
            hop_rx,
            return_slot,
            login_scene: None,
            outfit: OutfitWindow::default(),
            groups_module: false,
            presence_module: true,
            caps: None,
            group: None,
            group_requests: None,
            avatar_properties: None,
            async_engine: None,
            last_group_profile_request: (Uuid::nil(), now),
            always_run: None,
            pending_update: None,
            pending_transit: None,
            pending_active_group: None,
            pending_set_appearance: None,
            pending_now_wearing: None,
            pending_animations: VecDeque::new(),
            return_wait: false,
            return_started: false,
            active_group_resolved: false,
            throttle,
            throttle_clock,
            feed,
            queue_empty_at: now,
            handshake_reply: None,
            names: None,
            map_blocks: None,
            derez: HashMap::new(),
            image_seq: ImageSequences::default(),
            bake: None,
            viewer_agent: Uuid::nil(),
            viewer_session: Uuid::nil(),
            wearables_due: VecDeque::new(),
        })
    }

    #[cfg(test)]
    fn advance_throttle(&mut self, by: Duration) {
        self.throttle_clock.advance(by);
    }

    /// Publish this circuit's window length onto the shared gauge.
    /// The gauge is the sum of these contributions. Drop clears this one.
    fn publish_unacked(&mut self) {
        self.set_unacked_gauge(u64::try_from(self.unacked.len()).unwrap_or(u64::MAX));
    }

    fn set_unacked_gauge(&mut self, waiting: u64) {
        let previous = self.published_unacked;
        if let Some(udp) = &self.udp {
            if waiting > previous {
                udp.unacked.fetch_add(waiting - previous, Ordering::Relaxed);
            } else if waiting < previous {
                udp.unacked.fetch_sub(previous - waiting, Ordering::Relaxed);
            }
        }
        self.published_unacked = waiting;
    }
    fn time_until_work(&self) -> Duration {
        let now = Instant::now();
        let mut wait = self.resend_at.saturating_duration_since(now);
        if let Some(due) = self.wearables_due.front() {
            wait = wait.min(due.saturating_duration_since(now));
        }
        if self.peer.is_some() {
            wait = wait.min(self.ping_at.saturating_duration_since(now));
            if !self.pending_acks.is_empty() {
                wait = wait.min(self.ack_at.saturating_duration_since(now));
            }
            if self.unacked.len() <= ACK_STALL {
                let throttle_now = self.throttle_clock.now_secs();
                if !self.pending_land.is_empty() {
                    wait = wait.min(self.throttle.wait(LAND, throttle_now));
                }
                if self.pending_wind.is_some() {
                    wait = wait.min(self.throttle.wait(WIND, throttle_now));
                }
                if !self.pending_task.is_empty() {
                    wait = wait.min(self.throttle.wait(TASK, throttle_now));
                }
                if !self.pending_asset.is_empty() {
                    wait = wait.min(self.throttle.wait(ASSET, throttle_now));
                }
                if self.pending_task.len() < QUEUE_EMPTY_BELOW
                    && self
                        .feed
                        .as_ref()
                        .is_some_and(|feed| feed.updates.has_updates())
                {
                    wait = wait.min(self.queue_empty_at.saturating_duration_since(now));
                }
            }
        }
        wait
    }
    async fn maintain(&mut self, sock: &impl DatagramIo) -> Result<(), CircuitError> {
        self.flush_motion();
        self.drain_hop(sock).await?;
        self.drain_map_blocks().await?;
        if self.leave {
            return Err(CircuitError::Departed);
        }
        let now = Instant::now();
        if now >= self.resend_at {
            self.resend_at = now + RESEND_INTERVAL;
            let timeout = if self.paused {
                self.timing.paused_ack_timeout
            } else {
                self.timing.ack_timeout
            };
            // AckTimeout starts when the viewer is mapped, which is when C#
            // constructs LLUDPClient inside HandleUseCircuitCode. LoginConnectWait
            // owns an unopened ViaLogin circuit. serve_one has no peer until then
            // either, so it does not inherit a timeout from the moment serving began.
            if let Some(peer) = self.peer
                && now.duration_since(self.last_received) > timeout
            {
                self.send_disable(sock, peer).await?;
                return Err(CircuitError::Timeout);
            }
            if let Some(peer) = self.peer {
                if !self.unacked.is_empty() {
                    self.last_oldest = self.unacked.oldest_or(self.last_oldest);
                }
                let batch = self.unacked.poll_uncommitted(now.into_std(), self.rto);
                let mut resent = 0_u64;
                let mut held = false;
                for seq in batch.due {
                    let Some(payload) = self.unacked.payload(seq) else {
                        continue;
                    };
                    let size = packet::raw_len(&payload.bytes, payload.coding == Coding::Zero);
                    if !self
                        .throttle
                        .try_spend(RESEND, size, self.throttle_clock.now_secs())
                    {
                        held = true;
                        break;
                    }
                    let bytes = wire(payload, seq, true, true);
                    self.unacked.commit_resend(seq, now.into_std());
                    let _ = sock.send_to(&bytes, peer).await;
                    resent = resent.saturating_add(1);
                }
                if held {
                    let ready = self.throttle.wait(RESEND, self.throttle_clock.now_secs());
                    let sooner = now + ready;
                    if sooner < self.resend_at {
                        self.resend_at = sooner;
                    }
                }
                if let Some(udp) = &self.udp {
                    udp.resends.fetch_add(resent, Ordering::Relaxed);
                }
                self.publish_unacked();
            }
        }
        let Some(peer) = self.peer else {
            return Ok(());
        };
        if Instant::now() >= self.ack_at {
            self.flush_acks(sock, peer).await?;
        }
        if now >= self.ping_at {
            self.ping_at = now + PING_INTERVAL;
            self.send_ping(sock, peer).await?;
        }
        self.take_initial_land();
        // Ahead of the frame's patches, because a reply held in an earlier pass
        // is older than one this pass takes and the bucket is a FIFO
        // (`udp.land-reply-hold`).
        self.take_held_land();
        self.take_terrain_patches();
        self.drain_land(sock, peer).await?;
        self.take_wind();
        self.drain_wind(sock, peer).await?;
        self.take_avatar_packets()?;
        // The member blocks the outbox has room for, ahead of the drain that
        // empties it and behind the avatar feed, which keeps the priority this
        // loop had before the hold existed (Q762).
        self.take_member_blocks();
        self.release_wearables(now)?;
        self.drain_task(sock, peer).await?;
        if self.take_entity_updates()? {
            self.drain_task(sock, peer).await?;
        }
        // Last of the four, because the pin inspects its outboxes in ascending
        // category number and `Asset` is 6 against the task outbox's 4
        // (`LLUDPClient.DequeueOutgoing` 528-540: "queues with a lower
        // `ThrottleOutPacketType` number will see their packet get sent first").
        // A transfer answer therefore leaves behind everything the task bucket
        // already held when this pass started, which is the order a viewer
        // opening a notecard sees the region's other traffic in.
        self.drain_asset(sock, peer).await?;
        Ok(())
    }

    /// Other avatars' full updates, appearances and kills, which C# writes
    /// straight onto the task outbox, behind what is already there. Only
    /// while the waiting task packets and the unacknowledged ones leave room
    /// in the reliable window: a viewer that stops acknowledging leaves them
    /// in the feed, whose bound (`region.avatar-packets`) then applies.
    ///
    /// The room is counted in datagrams and a message leaves as many as the
    /// split makes of it, so the feed is taken one packet at a time and each
    /// message is admitted whole or held whole. A message that does not fit
    /// waits in [`Self::held_avatar`], in the slot of **its own category**, for
    /// the slots it needs, and leaves before anything the region sends next on
    /// that category: a whole refusal of a valid reply loses it, because the
    /// feed's slot is spent either way and a later acknowledgement frees room
    /// for a message that is already gone (Q884). A message no window will ever
    /// carry never reaches this loop — the splitter refuses it first
    /// (`udp.split-datagrams`) — so what waits here is room a draining window
    /// can still give.
    ///
    /// The feed is asked **one category at a time** and in
    /// [`ferroan_scene::PacketCategory::ALL`]'s order, which is the order
    /// `LLUDPClient.DequeueOutgoing` (528-540) inspects the pin's own three
    /// outboxes in. That is what keeps a full bucket from reaching past another
    /// bucket's packets: with one feed queue for all three the head was the
    /// only packet the circuit could take, so a transfer answer larger than the
    /// window filled the asset bucket, held its next chunk and stopped the
    /// whole pass, and a health update behind the chunks never left although
    /// the task outbox had credit and nothing was unacknowledged (Q939).
    ///
    /// The room is the room of the bucket the message joins
    /// ([`Self::bucket_room`]), counted again for every message, and the three
    /// buckets are not pooled: the dwell reply the pin writes on the Land
    /// category is admitted against `pending_land`, a transfer answer's against
    /// `pending_asset` and the rest against the task outbox, each over the same
    /// unacknowledged set. One shared budget let the dwell replies spend the
    /// whole window while the bucket they joined grew past it (Q884).
    ///
    /// The guard and that room are two layers and not one check. The guard
    /// keeps a circuit whose task outbox is full from taking anything at all,
    /// so those packets stay in the feed under `region.avatar-packets`; the
    /// per-message room is what stops `pending_land` growing past the window
    /// while the guard is still open. The guard stays on the task outbox alone
    /// though the feed is now asked per category: a guard of its own per
    /// category would let a circuit whose task outbox is full go on taking land
    /// and asset packets, which is a change to what this loop has always
    /// refused and not the coupling Q939's finding is about.
    fn take_avatar_packets(&mut self) -> Result<(), CircuitError> {
        let Some(updates) = self.feed.as_ref().map(|feed| Arc::clone(&feed.updates)) else {
            return Ok(());
        };
        // Each category's held head goes first, ahead of everything the region
        // sends next on that category. When the slots it needs are still short
        // it goes back and that category takes nothing else, so the feed's
        // order holds and the reply is not passed by its own successor. The
        // hold was reported when it was taken and is not reported again: it is
        // one episode, not a new one per frame.
        for &bucket in &AvatarBucket::ALL {
            let slot = bucket.category().slot();
            let Some(held) = self.held_avatar[slot].take() else {
                continue;
            };
            if held.payloads.0.len() <= self.bucket_room(held.bucket) {
                self.avatar_message(held.payloads, held.bucket);
            } else {
                self.held_avatar[slot] = Some(held);
            }
        }

        // Nothing is taken from the feed while the task outbox has no room.
        // The guard is the one this loop carried before the fix, and it stays
        // on the task outbox alone though a third bucket has joined since
        // (Q939): taking a packet out of the feed in order to hold it is
        // exactly what `udp.avatar-hold` reports. Q884's reasoning is that a
        // delay the pass could avoid by not taking the packet should not be
        // reported at all, so the coarse gate stays coarse and the packets stay
        // in the feed, where `region.avatar-packets` bounds and reports them.
        // The room the message actually joins is charged inside the loop, and
        // that check is the bound the finding adds and the one that is right
        // per bucket: a pass spends at most one of each category's feed slots
        // per hold episode, and the rest wait there rather than joining a
        // queue nothing drains (Q884).
        while self.task_room() > 0 {
            let mut took = false;
            for &queued in &AvatarBucket::ALL {
                // The feed's queue for this bucket, and the slot this bucket's
                // held head waits in. The two enums are the pin's three
                // categories on either side of the boundary: the feed
                // classifies the region's packet and this classifies the
                // circuit's, over the same three pin lines
                // (`LLClientView.cs` 4437-4450, 3758, 3769, 3802, 3820).
                let category = queued.category();
                // A category whose head is held takes nothing more: the held
                // message leaves before its successor, and passing it by would
                // deliver the estate's ids after the update that already
                // replaced them (Q884). The other two categories go on
                // regardless, which is the difference Q939's finding is about.
                if self.held_avatar[category.slot()].is_some() {
                    continue;
                }
                let Some(packet) = updates
                    .take_avatar_packets_on(category, 1)
                    .into_iter()
                    .next()
                else {
                    continue;
                };
                took = true;
                // The pin writes each packet on the category of its own: the dwell
                // reply on the land category (`OutPacket(pd,
                // ThrottleOutPacketType.Land)`, `LLClientView.cs` 4437-4450), a
                // transfer answer's header and its chunks on `Asset` (3758, 3769,
                // 3802 and 3820), everything else on the task outbox. `drain_land`,
                // `drain_asset` and `drain_task` each gate their own bucket on its
                // own throttle and reliable window, as the pin's three outboxes do.
                // The bucket is taken before the encoding so a message held here
                // leaves on the same category the next one would.
                // The packet's own bucket, read back off the packet rather than
                // carried down from the queue it waited in: this is the figure
                // the outbox, the throttle charge and the resend count all take,
                // and it is the circuit's answer and not the region's.
                let bucket = avatar_bucket(&packet);
                let payloads = match self.avatar_payloads(&packet) {
                    Ok(payloads) => payloads,
                    // A message this circuit cannot carry — a list past the
                    // count byte, a fixed part at the split size, a section or a
                    // message past the split budget, or one datagram past
                    // `MAX_DATAGRAM` — is dropped with the readout
                    // `encode_payload` already reported, and the batch goes on.
                    // The feed's slot is spent either way, so a refusal must not
                    // end the serving loop or discard the updates waiting behind
                    // it (Q884).
                    Err(CircuitError::TooLarge | CircuitError::Split(_)) => continue,
                    Err(error) => return Err(error),
                };
                // The window is checked once for the message and not between its
                // datagrams, the policy [`Self::send_message`] already follows and
                // [`docs/found/Q884.md`](../../../docs/found/Q884.md) records. The
                // message cannot carry more datagrams than the whole window: the
                // splitter stops at `split::MAX_DATAGRAMS`, which is
                // `reliability::MAX_UNACKED` and the most any admission can take,
                // and answers `SplitError::TooManyDatagrams` before it allocates
                // the excess (`udp.split-datagrams`, Q884). What is left is room
                // that only a draining window can give, so a message that does not
                // fit waits and the messages behind it keep the order the region
                // sent them instead of being passed by it.
                // The bucket's room is read again here and not carried down from
                // the last message: everything admitted since then has left the
                // feed and joined the bucket, and each of its datagrams is a
                // window commitment exactly like the ones this message would spend
                // (Q884).
                if payloads.0.len() > self.bucket_room(bucket) {
                    self.held_avatar[category.slot()] = Some(HeldAvatar { bucket, payloads });
                    if category == ferroan_scene::PacketCategory::Land {
                        // The dwell reply is the message that grows `pending_land`,
                        // so this is the readout `udp.land-admission` holds: the
                        // land bucket and the unacknowledged set together have
                        // taken the whole window, which is what stopped the growth
                        // (Q884).
                        ferroan_diag::hit(&ferroan_diag::Hit {
                            id: UDP_LAND_ADMISSION,
                            kind: Kind::Soft,
                            configured: MAX_UNACKED as u64,
                            observed: (self.pending_land.len() + self.unacked.len()) as u64,
                            action: ferroan_diag::Action::Delay,
                            route: "udp",
                            agent_id: None,
                        });
                    }
                    ferroan_diag::hit(&ferroan_diag::Hit {
                        id: UDP_AVATAR_HOLD,
                        kind: Kind::Soft,
                        configured: AvatarBucket::ALL.len() as u64,
                        observed: self
                            .held_avatar
                            .iter()
                            .filter(|held| held.is_some())
                            .count() as u64,
                        action: ferroan_diag::Action::Delay,
                        route: "udp",
                        agent_id: None,
                    });
                    // The pass goes on to the other two categories. The chunk waits in its
                    // own category's slot and the task packet behind it in the feed is the
                    // task queue's head, which is the difference Q939's finding is about; one
                    // message per category and never a queue is what keeps this bounded, and a
                    // category whose slot is occupied is skipped above rather than taken from.
                    continue;
                }
                // A message the pin splits queues as one entry per datagram, so
                // the window, the throttle and the resend count each of them on
                // its own, as `SendPacketData` counts each datagram it sends
                // (`LLUDPServer.cs` 763-830), and every one of them joins the
                // bucket before the next message is taken from the feed.
                self.avatar_message(payloads, bucket);
            }
            if !took {
                // Every category was empty or already held one message, so this
                // pass has spent what the feed and the window will give it and the
                // rest wait where they are: in the feed under `region.avatar-packets`
                // or in a held slot under `udp.avatar-hold`.
                break;
            }
        }

        Ok(())
    }

    /// Queue one admitted avatar message on the bucket the pin writes it to.
    fn avatar_message(&mut self, payloads: Payloads, bucket: AvatarBucket) {
        match bucket {
            AvatarBucket::Land => self.pending_land.extend(payloads),
            AvatarBucket::Asset => self.pending_asset.extend(payloads),
            AvatarBucket::Task => self.pending_task.extend(payloads),
        }
    }

    /// `BeginFireQueueEmpty` for the task category: when its outbox holds
    /// fewer than five packets and the feed has updates, at most every 20 ms,
    /// take what the task bucket drips in 30 ms and queue full, then compressed,
    /// then probes, then terse, then object animations, then plain material
    /// packets. True when packets were queued.
    fn take_entity_updates(&mut self) -> Result<bool, CircuitError> {
        let Some(feed) = self.feed.as_ref() else {
            return Ok(false);
        };
        let now = Instant::now();
        if self.unacked.len() > ACK_STALL
            || self.pending_task.len() >= QUEUE_EMPTY_BELOW
            || now < self.queue_empty_at
            || !feed.updates.has_updates()
        {
            return Ok(false);
        }
        self.queue_empty_at = now + QUEUE_EMPTY_INTERVAL;
        let budget = self.throttle.bytes_can_send(TASK, QUEUE_EMPTY_MS);
        let region_handle = self.arrival.region_handle;
        let room = MAX_UNACKED.saturating_sub(self.unacked.len() + self.pending_task.len());
        let crate::TaskPackets {
            full,
            compressed,
            probes,
            terse: blocks,
            materials,
            animations,
            kills,
        } = crate::TaskBatch::drain(feed.updates.as_ref(), region_handle, budget, room);
        let mut queued = !full.is_empty() || !compressed.is_empty() || !probes.is_empty();
        for bytes in full {
            self.pending_task.push_back(Payload {
                bytes,
                coding: Coding::Preencoded,
                reliable: true,
            });
        }
        for bytes in compressed {
            // CompressedObjectHeader sets the zero-code flag on an unencoded template.
            self.pending_task.push_back(Payload {
                bytes,
                coding: Coding::Preencoded,
                reliable: true,
            });
        }
        for bytes in probes {
            // ObjectUpdateCachedHeader is reliable and not zero-coded.
            self.pending_task.push_back(Payload {
                bytes,
                coding: Coding::Plain,
                reliable: true,
            });
        }
        let time_dilation = feed.updates.time_dilation();
        for packet in terse_packets(region_handle, &blocks, time_dilation) {
            // `terseUpdateHeader` zero-codes a message the template leaves
            // plain. `terse_packets` already chunks at the payload bound and
            // the pin's `ImprovedTerseObjectUpdate` is not split, so this
            // answers one datagram per chunk.
            self.pending_task
                .extend(encode_payload(&packet)?.set_coding(Coding::Zero));
            queued = true;
        }
        for bytes in animations {
            // `ObjectAnimationHeader` is reliable and not zero-coded.
            self.pending_task.push_back(Payload {
                bytes,
                coding: Coding::Plain,
                reliable: true,
            });
            queued = true;
        }
        for bytes in materials {
            // `GenericStreamingMessageHeader` is reliable and not zero-coded.
            self.pending_task.push_back(Payload {
                bytes,
                coding: Coding::Plain,
                reliable: true,
            });
            queued = true;
        }
        // `SendKillObject` runs at the end of `ProcessEntityUpdates`, before
        // properties. `kill_packets` already chunks the local ids and the pin's
        // `KillObjectPacket` is not split, so each packet answers one datagram.
        for packet in kill_packets(&kills) {
            self.pending_task.extend(encode_payload(&packet)?);
            queued = true;
        }
        // `HandleQueueEmpty` gives properties the same fresh task budget.
        let property_budget = self.throttle.bytes_can_send(TASK, QUEUE_EMPTY_MS);
        let properties = feed.updates.take_properties(property_budget);
        for bytes in properties.objects {
            self.pending_task.push_back(Payload {
                bytes,
                coding: Coding::Preencoded,
                reliable: true,
            });
            queued = true;
        }
        for bytes in properties.families {
            self.pending_task.push_back(Payload {
                bytes,
                coding: Coding::Zero,
                reliable: true,
            });
            queued = true;
        }
        Ok(queued)
    }

    /// `SendInitialData` asked for another pass. ViaLogin ignores it: the
    /// frame also withholds the request when the teleport flags are not zero.
    fn take_initial_land(&mut self) {
        let requested = self
            .feed
            .as_ref()
            .is_some_and(|feed| feed.updates.take_land_pass());
        if requested && land_at_initial(self.arrival.teleport_flags) {
            self.enqueue_staged_land();
        }
    }

    /// One terrain-and-overlay pass. Pin8 calls `SendLayerData` first, on a
    /// pool thread, then `SendLandParcelOverlay` on this thread. The capture's
    /// socket shows the overlay ahead of the first land terrain datagram, so
    /// the FIFO is overlay chunks, then the staged patches.
    fn enqueue_staged_land(&mut self) {
        self.pending_land
            .extend(self.staged_overlay.iter().cloned());
        self.pending_land.extend(self.staged_land.iter().cloned());
    }

    async fn drain_land(
        &mut self,
        sock: &impl DatagramIo,
        peer: SocketAddr,
    ) -> Result<(), CircuitError> {
        while !self.pending_land.is_empty() && self.unacked.len() <= ACK_STALL {
            let Some(payload) = self.pending_land.pop_front() else {
                break;
            };
            if !self.spend(LAND, &payload) {
                self.pending_land.push_front(payload);
                break;
            }
            self.send_payload(sock, peer, payload, true).await?;
        }
        Ok(())
    }

    /// The frame's terrain patches for this viewer, onto the land bucket.
    /// The pin's legacy `SendToClients` (`TerrainModule.cs` 1126-1165) sends
    /// one plain `SendLayerData` per changed patch to every client — the
    /// spiral's land path says "zero code is not as spec" (1783) and stays
    /// plain, like the arrival's own land packets — and each payload is
    /// reliable, so they join `pending_land` and ride out on the land
    /// bucket's ACK gate. The transfer waits on that same gate. `drain_land`
    /// sends while `unacked` is at or below `ACK_STALL`, and past it nothing
    /// leaves, so a viewer that stops acknowledging would otherwise leave
    /// patches piling onto `pending_land` with nothing draining it. They wait
    /// in the feed instead, where `region.terrain-patches` bounds them, the
    /// shape `take_avatar_packets` gives the avatar queue and
    /// `region.avatar-packets`. An encode failure is already reported through
    /// its own limit id; a one-patch `LayerData` carries no variable block, so
    /// it stays one datagram and far under the bound.
    ///
    /// One pass moves at most the room the reliable window leaves, the cap
    /// `take_avatar_packets` computes for the avatar outbox: `pending_land` is
    /// a queue of its own and `drain_land` sends on the ack gate and the LAND
    /// budget, so a viewer whose acknowledgements or whose budget run slower
    /// than the frame's production would otherwise grow it past the feed's
    /// bound. What does not move stays in the feed, where
    /// `region.terrain-patches` bounds it and reports.
    fn take_terrain_patches(&mut self) {
        // The land bucket's ACK gate, the comparison `drain_land` sends on:
        // past the stall nothing leaves, so moving patches now would only grow
        // a queue nothing drains. They stay in the feed, bounded there.
        if self.unacked.len() > ACK_STALL {
            return;
        }
        // The room left under the reliable window over what the land bucket
        // already holds — the arrival's own land packets and the overlay chunks
        // ride ahead of these — the same subtraction `take_avatar_packets`
        // makes for the bucket a dwell reply joins (`land_room`).
        let room = self.land_room();
        if room == 0 {
            return;
        }
        let layers = self
            .feed
            .as_ref()
            .map(|feed| feed.updates.take_terrain_patches(room))
            .unwrap_or_default();
        for layer in layers {
            let mut message = LayerData::default();
            message.layer_id.type_ = layer.kind;
            message.layer_data.data = layer.data;
            if let Ok(payloads) = encode_payload(&message) {
                self.pending_land.extend(payloads);
            }
        }
    }

    /// The held region-handle replies, onto the land bucket (Q916).
    ///
    /// The pin queues packet 310 on the Land category and its queue has no
    /// depth bound, so a reply waits behind the ack gate and the LAND budget
    /// and then leaves. `pending_land` is that queue and
    /// [`Self::land_room`] bounds what may join it, so a reply that does not
    /// fit waits in [`Self::held_land`] instead of being refused: the viewer's
    /// landmark list is waiting on it, and the acknowledgement that would free
    /// the room frees it for nothing once the reply is gone.
    ///
    /// The room is read again for every reply and the ack gate is
    /// [`Self::drain_land`]'s own, so this pass never spends a slot the bucket
    /// cannot carry. A reply admitted here rides out on the same `drain_land`
    /// call the arrival's land packets use, ahead of nothing and behind the
    /// bucket's own head, which is the order the pin's queue gives it.
    fn take_held_land(&mut self) {
        while let Some(front) = self.held_land.front() {
            if front.0.len() > self.land_room() {
                break;
            }
            let Some(payloads) = self.held_land.pop_front() else {
                break;
            };
            self.pending_land.extend(payloads);
        }
    }

    /// The frame's wind `LayerData` for this viewer, onto the wind slot.
    /// `SendWindData` writes the cached packet on every wind update; the
    /// packet is reliable and zero-coded like the pin's, and a slot that
    /// waits on the wind bucket is replaced by the next update: wind is a
    /// state broadcast and the viewer keeps the newest. An encode failure is
    /// already reported through its own limit id; a 16×16 wind packet carries
    /// no variable block, stays one datagram and far under the bound.
    fn take_wind(&mut self) {
        let Some(feed) = self.feed.as_ref() else {
            return;
        };
        let Some(packet) = feed.updates.take_wind() else {
            return;
        };
        let mut message = LayerData::default();
        message.layer_id.type_ = packet.kind;
        message.layer_data.data = packet.data;
        if let Ok(payloads) = encode_payload(&message) {
            // `SendWindData` sets `Header.Zerocoded = true` (LLClientView.cs
            // 1937) although the template leaves LayerData unencoded — the
            // spiral land path says "zero code is not as spec" (1783) and
            // stays plain. `build_raw` keeps the flag only when zero-encoding
            // is no larger, exactly as `SendPacketData` decides.
            //
            // The packet is reliable. `CreateLayerDataPacketStandardSize`
            // constructs it with `new LayerDataPacket { ... }`
            // (TerrainCompressor.cs 69) and that generated header carries
            // `Reliable = true` with `Zerocoded = false` (measured on
            // UtopiaSkye.OpenMetaverse 1.2.9, libopenmetaverse a3596616);
            // `SendWindData` sets only the zero-code bit and never clears the
            // reliable one, so `LLUDPServer.SendPacketData` reads
            // `MSG_RELIABLE` out of the flag byte and installs
            // `ResendUnacked` (LLUDPServer.cs 820–821). The wind oracle
            // records the constructed header, and the circuit test asserts
            // both flags on the datagram that leaves.
            //
            // The slot holds one datagram, and `LayerData` carries no variable
            // block: the pin sends it whole and the default splitter answers
            // one datagram for it. `into_single` answers `None` for a message
            // that did split rather than letting the slot drop the rest, so a
            // wind template that ever grew a variable block leaves this slot
            // empty and visible instead of quietly truncated.
            if let Some(payload) = payloads
                .set_coding(Coding::Zero)
                .set_reliable(true)
                .into_single()
            {
                self.pending_wind = Some(payload);
            }
        }
    }

    async fn drain_wind(
        &mut self,
        sock: &impl DatagramIo,
        peer: SocketAddr,
    ) -> Result<(), CircuitError> {
        // Reliable, like the land path: the wind bucket gates the packet until
        // it is waiting, and the retry window then decides when it may leave,
        // stalling at `ACK_STALL` rather than answering `TooManyUnacked` from
        // `send_payload` for a viewer that has stopped acknowledging.
        while self.pending_wind.is_some() && self.unacked.len() <= ACK_STALL {
            let Some(payload) = self.pending_wind.take() else {
                break;
            };
            if !self.spend(WIND, &payload) {
                self.pending_wind = Some(payload);
                break;
            }
            // The payload carries the flag `take_wind` set from the pin's
            // header, so a wrong value there leaves the wire wrong and the
            // test red, as `drain_task` reads it too.
            let reliable = payload.reliable;
            self.send_payload(sock, peer, payload, reliable).await?;
        }
        Ok(())
    }

    async fn drain_task(
        &mut self,
        sock: &impl DatagramIo,
        peer: SocketAddr,
    ) -> Result<(), CircuitError> {
        while !self.pending_task.is_empty() && self.unacked.len() <= ACK_STALL {
            let Some(payload) = self.pending_task.pop_front() else {
                break;
            };
            if !self.spend(TASK, &payload) {
                self.pending_task.push_front(payload);
                break;
            }
            if self.pending_teleports > 0
                && ferroan_protocol::MsgId::decode(&payload.bytes)
                    .is_ok_and(|(id, _)| id == TeleportLocal::ID)
            {
                self.pending_teleports -= 1;
            }
            let reliable = payload.reliable;
            self.send_payload(sock, peer, payload, reliable).await?;
        }
        Ok(())
    }

    /// A transfer answer leaves on the asset bucket, behind the same ack gate
    /// the task outbox sends on.
    ///
    /// `SendAsset` writes its header, each of its chunks and
    /// `SendAssetNotFound` on `ThrottleOutPacketType.Asset`
    /// (`LLClientView.cs` 3758, 3769, 3802 and 3820), and the pin keeps one
    /// outbox and one token bucket per category (`LLUDPClient.cs` 156,
    /// 224-231), so the bucket is the only figure that says what rate a viewer
    /// opening a notecard is served at. A viewer that advertises `Task` and
    /// `Asset` differently — the bot's own blob sets them 219 kB/s and 79 kB/s
    /// once `SetThrottles` has scaled by 0.125 and rescaled the 768 kB/s total
    /// back under `client_throttle_max_bps` (`throttle.rs` 383-402) — is served
    /// at the second, and charging the answer to the first would serve it at a
    /// rate neither figure produced (Q939).
    ///
    /// The gate is [`Self::drain_task`]'s and not a stricter one: a viewer that
    /// has stopped acknowledging leaves the answer queued rather than answering
    /// `TooManyUnacked` from `send_payload`, and what waits here is bounded by
    /// [`Self::asset_room`] and, behind it, by `region.avatar-packets` on the
    /// feed.
    async fn drain_asset(
        &mut self,
        sock: &impl DatagramIo,
        peer: SocketAddr,
    ) -> Result<(), CircuitError> {
        while !self.pending_asset.is_empty() && self.unacked.len() <= ACK_STALL {
            let Some(payload) = self.pending_asset.pop_front() else {
                break;
            };
            if !self.spend(ASSET, &payload) {
                self.pending_asset.push_front(payload);
                break;
            }
            let reliable = payload.reliable;
            self.send_payload(sock, peer, payload, reliable).await?;
        }
        Ok(())
    }

    /// True when this category can carry `payload` right now. The size is the
    /// reliable datagram that would leave, including the header.
    fn spend(&mut self, category: usize, payload: &Payload) -> bool {
        let size = packet::raw_len(&payload.bytes, payload.coding == Coding::Zero);
        self.throttle
            .try_spend(category, size, self.throttle_clock.now_secs())
    }

    fn enqueue_task<M: Msg>(&mut self, message: &M) -> Result<(), CircuitError> {
        let payloads = encode_payload(message)?;
        // A message the pin splits joins the outbox whole or is refused whole,
        // and the outbox holds at most [`MAX_TASK_OUTBOX`] queued datagrams, as
        // [`Self::admits_whole`] says. The wearables reply the login fires is
        // the message on this path that grows.
        if let Err(bound) = self.admits_whole(payloads.0.len()) {
            self.refuse_whole_message(bound);
            return Ok(());
        }
        self.pending_task.extend(payloads);
        if M::ID == TeleportLocal::ID {
            self.pending_teleports += 1;
        }
        Ok(())
    }

    /// `UseCircuitCode` seats the constructor wearables unless arrival supplied
    /// a snapshot, and never replaces one already seated.
    fn seat_bake(&mut self, expect: &CircuitExpect) {
        self.viewer_agent = expect.agent_id;
        self.viewer_session = expect.session_id;
        if self.bake.is_none() {
            self.bake = Some(
                self.arrival
                    .bake
                    .clone()
                    .unwrap_or_else(crate::viewer_bakes::BakeSnapshot::constructor),
            );
        }
    }

    /// `HandlerAgentSetAppearance` (`LLClientView.cs` 9332): read the size, the
    /// visual-parameter bytes and the texture entry, and post them to the frame
    /// as `Client_OnSetAppearance`. `SerialNum` is not read (C# ignores it) and
    /// `WearableData` is not read here (it feeds `UpdateBakedTextureCache`,
    /// which is not ported — D171; see `docs/found/Q52.md`). The packet is bounded by
    /// the datagram and zero-expansion limits, and the texture entry again by
    /// `texture.bytes` when the frame applies it.
    ///
    /// A full inbound queue keeps the latest post instead of dropping it, as it
    /// keeps [`Self::always_run`] and [`Self::pending_update`] (D39: a refused
    /// no-answer post waits on its circuit, the latest only). C# never drops it:
    /// `HandlerAgentSetAppearance` invokes `OnSetAppearance` from the packet
    /// handler, and a viewer sends `AgentSetAppearance` once per bake and does
    /// not resend, so a drop would leave the grey or Ruth avatar this row exists
    /// to fix until the next outfit change.
    fn forward_set_appearance(&mut self, expect: &CircuitExpect, appearance: &AgentSetAppearance) {
        if self.login_scene.is_none() {
            return;
        }
        let size = appearance.agent_data.size;
        self.pending_set_appearance = Some((
            expect.agent_id,
            ferroan_scene::set_appearance::SetAppearanceInput {
                size: [size.x, size.y, size.z],
                visual_params: appearance
                    .visual_param
                    .iter()
                    .map(|param| param.param_value)
                    .collect(),
                texture_entry: appearance.object_data.texture_entry.clone(),
            },
        ));
        self.flush_motion();
    }

    /// `Client_OnRequestWearables` starts one delayed reply. Past eight waiting
    /// fires the newest request is dropped.
    fn note_wearables(&mut self, expect: &CircuitExpect) {
        self.viewer_agent = expect.agent_id;
        self.viewer_session = expect.session_id;
        if self.wearables_due.len() >= MAX_PENDING_WEARABLES {
            ferroan_diag::drop_bound(
                UDP_WEARABLES_PENDING,
                Kind::Hard,
                MAX_PENDING_WEARABLES as u64,
                self.wearables_due.len() as u64 + 1,
                "wearables",
            );
            return;
        }
        self.wearables_due
            .push_back(Instant::now() + WEARABLES_DELAY);
    }

    /// Send the wearables once the four second delay has passed.
    /// A missing snapshot, including a far hop, sends nothing.
    ///
    /// The list is the outfit the viewer is wearing **now**, not the one it
    /// arrived in. `Client_OnRequestWearables` (`AvatarFactoryModule.cs`
    /// 1275-1288) sends `sp.Appearance.Wearables` when the delay expires, and
    /// that is the same list `Client_OnAvatarNowWearing` 1344 replaced and
    /// `SetAppearanceAssets` 940-1002 updates in place; the frame holds it in
    /// [`OutfitWindow`], which the region hands this circuit (Q917 FIX 1). A
    /// circuit the region has not armed, or a viewer the frame holds no outfit
    /// for, sends the seated snapshot: that is the pin's null-presence leg
    /// (1286-1287) and the constructor appearance `LLLoginService.cs` 1069-1073
    /// gives a login the avatar service answered nothing for. The serial is the
    /// seated one, because nothing on this path writes `Appearance.Serial`.
    fn release_wearables(&mut self, now: Instant) -> Result<(), CircuitError> {
        while self.wearables_due.front().is_some_and(|due| *due <= now) {
            self.wearables_due.pop_front();
            let Some(mut snapshot) = self.bake.clone() else {
                continue;
            };
            if let Some(rows) = self.outfit.get(self.viewer_agent) {
                snapshot.slots = current_slots(&rows);
            }
            // The login list is still unbounded across slots, and the reply
            // now leaves as one datagram per split the pin makes for it. A
            // reply that does not become datagrams is refused and the circuit
            // stays up, as a reply past `udp.datagram` was, and one the
            // reliable window cannot carry whole is refused whole by
            // `enqueue_task` instead of admitted a datagram at a time (Q884).
            if let Err(error) = self.enqueue_task(&wearables_update(
                self.viewer_agent,
                self.viewer_session,
                &snapshot,
            )) && !matches!(error, CircuitError::TooLarge | CircuitError::Split(_))
            {
                return Err(error);
            }
        }
        Ok(())
    }

    /// `HandleAgentTextureCached` forces zerocode. `SendPacketData` keeps the
    /// coded form only when it is not larger, so a larger body stays plain, and
    /// it asks that of every datagram on its own (`LLUDPServer.cs` 774-793), so
    /// a reply the pin splits is coded datagram by datagram. This is the one
    /// send the circuit does not take from the template alone, because the
    /// coding question is answered by probing the wire form; the split decision
    /// is still the shared splitter's, and each datagram queues on its own
    /// (Q884).
    fn enqueue_forced_zerocode<M: Msg>(&mut self, message: &M) -> Result<(), CircuitError> {
        let datagrams = message.split_datagrams().map_err(split_refusal)?;
        let mut payloads: Vec<Payload> = Vec::with_capacity(datagrams.len());
        for bytes in datagrams {
            if bytes.len() + packet::HEADER_SIZE > MAX_DATAGRAM {
                ferroan_diag::refuse(
                    UDP_DATAGRAM,
                    Kind::Hard,
                    MAX_DATAGRAM as u64,
                    (bytes.len() + packet::HEADER_SIZE) as u64,
                    "udp",
                );
                return Err(CircuitError::TooLarge);
            }
            let mut probe = Vec::new();
            packet::build_raw(&bytes, true, 0, true, false, &[], &mut probe);
            let coding = if probe
                .first()
                .is_some_and(|flags| flags & ferroan_protocol::PacketFlags::ZEROCODED != 0)
            {
                Coding::Zero
            } else {
                Coding::Plain
            };
            payloads.push(Payload {
                bytes,
                coding,
                reliable: true,
            });
        }
        // The reply joins the outbox whole or not at all, and the outbox holds
        // at most [`MAX_TASK_OUTBOX`] queued datagrams, as [`Self::admits_whole`]
        // says of every message the pin splits: the coding is read out of each
        // datagram's own flags byte, but the window and the queue's own depth
        // are one bound for the whole reply (Q884).
        if let Err(bound) = self.admits_whole(payloads.len()) {
            self.refuse_whole_message(bound);
            return Ok(());
        }
        self.pending_task.extend(payloads);
        Ok(())
    }

    /// The payloads one waiting avatar packet leaves as, or the refusal
    /// this circuit makes of it. Split out of [`Self::take_avatar_packets`]
    /// so a refusal is a value the batch can act on instead of an error
    /// that leaves it (Q884).
    fn avatar_payloads(&self, packet: &AvatarPacket) -> Result<Payloads, CircuitError> {
        Ok(match packet {
            AvatarPacket::CameraConstraint(packet) => encode_payload(packet)?,
            AvatarPacket::Full(update) => encode_payload(update)?,
            AvatarPacket::Appearance(appearance) => encode_payload(appearance)?,
            AvatarPacket::Kill(kill) => encode_payload(kill)?,
            AvatarPacket::Animation(animation) => encode_payload(animation)?,
            // `CoarseLocationUpdateHeader` leaves the reliable flag off.
            // The pin never splits this packet — `SendPacket`'s trigger
            // names `CoarseLocationUpdate` (691-692) — and the default
            // splitter answers it one datagram anyway.
            AvatarPacket::Coarse(coarse) => encode_payload(coarse)?.set_reliable(false),
            // `SendAlertMessage` is reliable and not zero-coded.
            AvatarPacket::Alert(alert) => encode_payload(alert)?,
            // `SendAgentAlertMessage` is reliable and not zero-coded
            // (`LLClientView.cs` 3232–3243), on the task category like
            // the chat seat's alert (`SendAgentAlertMessage` queues on
            // the task category).
            AvatarPacket::AgentAlert(alert) => encode_payload(alert)?,
            // `SendSimStats` writes the buffer with `SendUDPPacket`, so
            // the reliable flag stays off.
            AvatarPacket::SimStats(stats) => encode_payload(stats.as_ref())?.set_reliable(false),
            // `UpdateCreateInventoryItemPacket`'s constructor sets both
            // the reliable flag and zero coding, as the template says.
            AvatarPacket::CreateUpdate(packet) => encode_payload(packet.as_ref())?,
            // The walk's packets set `Header.Zerocoded` themselves
            // (`LLClientView.cs` 2706 and 2748) and go out through
            // `OutPacket` on the `Asset` category, reliable and
            // zero-coded as the template marks 281. Ferroan's circuit
            // carries them on the task outbox, the Q213 deviation.
            AvatarPacket::BulkUpdate(packet) => encode_payload(packet.as_ref())?,
            // `SendEconomyData` sets the reliable flag and the packet is
            // zero-coded (`LLClientView.cs` 3062–3088), as the template
            // says.
            AvatarPacket::EconomyData(packet) => encode_payload(packet)?,
            // `SendMoneyBalance` writes a reliable zero-coded reply
            // (2320–2338), as the template says.
            AvatarPacket::MoneyBalanceReply(packet) => encode_payload(packet)?,
            // `SendInstantMessage` builds the packet by hand, so the
            // template's zero coding does not apply (Q625).
            AvatarPacket::InstantMessage(packet) => im_payload(packet.as_ref())?,
            // Q921: the two packets `UserProfileModule.ProcessRequest` (200-215)
            // sends to a viewer that was waiting on an avatar another viewer
            // asked about. The region built both for this circuit's own agent, so
            // the default `encode_payload` gives -- reliable, and the coding the
            // template says -- is the whole of the work here, as it is for
            // `SimStats` above.
            AvatarPacket::AvatarPropertiesReply(packet) => encode_payload(packet.as_ref())?,
            AvatarPacket::AvatarInterestsReply(packet) => encode_payload(packet.as_ref())?,
            // `SendPayPrice` writes the reply on the task category
            // (2339–2371). The packet class defaults the reliable flag
            // on and the template leaves it unencoded, so the default
            // `encode_payload` gives — reliable, plain coding — is the
            // wire's, as the capture records.
            AvatarPacket::PayPriceReply(packet) => encode_payload(packet)?,
            // `SendRegionInfoToEstateMenu` ends with
            // `OutPacket(rinfopack, ThrottleOutPacketType.Task)`
            // (`LLClientView.cs` 6676), which is the task outbox and
            // reliable, and the template marks 142 `Zerocoded`, so
            // `encode_payload`'s two rules both apply as written.
            // `AgentData.SessionID` is `SessionId` (6640), the
            // circuit's own session, which the frame does not hold;
            // `viewer_session` is seated at `UseCircuitCode` from
            // `CircuitExpect.session_id`, and the frame only queues this
            // packet for a viewer whose circuit is open.
            AvatarPacket::RegionInfo(packet) => {
                // The arm binds a shared reference, so this clones the
                // message and not the box: `**packet` is the `RegionInfo`
                // and `encode_payload` takes `&M`.
                let mut stamped = (**packet).clone();
                stamped.agent_data.session_id = self.viewer_session;
                encode_payload(&stamped)?
            }
            // `SendEstateCovenantInformation` (Q724) writes the packet
            // with `OutPacket` on the `Task` category
            // (`LLClientView.cs` 6688), like `RegionInfo` above, but the
            // template marks 204 `Unencoded` and the packet class leaves
            // `Header.Zerocoded` off, so `encode_payload`'s coding rule
            // gives plain and its reliable rule gives the reliable flag
            // the packet class sets. The packet carries no `AgentData`, so
            // there is no session to stamp.
            AvatarPacket::EstateCovenantReply(packet) => encode_payload(packet.as_ref())?,
            // `SendTelehubInfo` (Q743) ends with
            // `OutPacket(packet, ThrottleOutPacketType.Task)`
            // (`LLClientView.cs` 6741), which is the task outbox and
            // reliable, and the template marks Low 10 `Unencoded` with the
            // packet class leaving `Header.Zerocoded` off, so
            // `encode_payload`'s two rules give plain exactly as they do
            // for `EstateCovenantReply` above. The frame built this one
            // from the installed telehub state and it carries no
            // `AgentData`, so there is no session to stamp.
            AvatarPacket::TelehubInfo(packet) => encode_payload(packet.as_ref())?,
            // `SendScriptRunningReply` (Q846) writes the packet with
            // `OutPacket(scriptRunningReply, ThrottleOutPacketType.Task)`
            // (`LLClientView.cs` 3706 at Pin10), the task outbox and
            // reliable; the template marks Low 244 `Unencoded` and the
            // pin's capture of it carries flag byte 64, `RELIABLE` with
            // `ZEROCODED` off, so `encode_payload`'s two rules give plain
            // exactly as they do for `TelehubInfo` above. The frame built
            // this one and it carries no `AgentData`, so there is no
            // session to stamp.
            AvatarPacket::ScriptRunningReply(packet) => encode_payload(packet.as_ref())?,
            // `SendEstateList` (Q617) ends with
            // `OutPacket(packet, ThrottleOutPacketType.Task)`
            // (`LLClientView.cs` 6562–6563), which is the task outbox and
            // reliable, and the template marks 260 `Zerocoded`, so
            // `encode_payload`'s two rules both apply as written.
            // `AgentData.SessionID` is `SessionId` (6519), the circuit's
            // own session, which the frame does not hold; the frame built
            // the packet for the viewer whose circuit is open.
            AvatarPacket::EstateAccessList(packet) => {
                let mut stamped = (**packet).clone();
                stamped.agent_data.session_id = self.viewer_session;
                encode_payload(&stamped)?
            }
            // `SendEstateExperiences` (Q720) ends the same way
            // (`LLClientView.cs` 6617–6618: `Header.Reliable = true` and
            // `OutPacket(packet, ThrottleOutPacketType.Task)`), and sets
            // `AgentData.SessionID = SessionId` at 6572 as `SendEstateList`
            // does at 6519, so the two arms stamp the same field. The reply
            // is one packet and not a chunk of one (6580–6587).
            AvatarPacket::EstateExperienceList(packet) => {
                let mut stamped = (**packet).clone();
                stamped.agent_data.session_id = self.viewer_session;
                encode_payload(&stamped)?
            }
            // `SendRegionHandshake` (Q621) writes the same packet the
            // login send does, from `RegionHandshakeHeader`
            // (`LLClientView.cs` 921–927: reliable and zero-coded, id 148)
            // and `m_udpServer.SendUDPPacket` at 1049, so
            // `encode_payload`'s two rules give the wire's bytes. The
            // packet carries no `AgentData`, so there is no session to
            // stamp. The pin's throttle category is `Unknown`, which this
            // circuit does not model; the task outbox carries it as it
            // carries `CreateUpdate` and `BulkUpdate` (Q213, Q683).
            AvatarPacket::RegionHandshake(packet) => encode_payload(packet.as_ref())?,
            // `ClientSendDetailedEstateData` (Q715): the estate floater's
            // reply, one packet at a time, reliable and zero-coded as the
            // template marks 260 and as both builders' `OutPacket` on the
            // task category writes it (`LLClientView.cs` 6563 and 6724).
            // `SendEstateList` sets `AgentData.SessionID = SessionId`
            // (6519) and `SendDetailedEstateData` sets no agent id and no
            // session (6698-6701), so the two are told apart by the method
            // name the pin's own builders write, and only the `setaccess`
            // packets take this circuit's session. The frame holds no
            // viewer's session, as it holds none for `RegionInfo`.
            AvatarPacket::EstateOwnerMessage(packet) => {
                let mut stamped = (**packet).clone();
                if stamped.method_data.method.as_slice()
                    == ferroan_scene::estate_floater::METHOD_SET_ACCESS
                {
                    stamped.agent_data.session_id = self.viewer_session;
                }
                encode_payload(&stamped)?
            }
            // `SendParcelMediaUpdate` (Q661) writes the packet with
            // `OutPacket` on the `Task` category
            // (`LLClientView.cs` 13096), and the template marks 420
            // `Unencoded` (`message_template.msg` 8991). The pin's own
            // packet class sets `Header.Reliable` and leaves `Zerocoded`
            // clear, so `encode_payload`'s two rules give the wire's bytes
            // as they do for `EstateCovenantReply` above; the captured
            // datagram in `fixtures/parcel-media` carries the `0x40`
            // reliable flag and no zero coding. Neither packet carries an
            // `AgentData`, so there is no session to stamp.
            AvatarPacket::ParcelMediaUpdate(packet) => encode_payload(packet.as_ref())?,
            // `SendParcelMediaCommand` (Q661) is the same shape: the `Task`
            // category (13078), 419 marked `Unencoded` (8978), the packet
            // class reliable and not zero-coded.
            AvatarPacket::ParcelMediaCommandMessage(packet) => encode_payload(packet.as_ref())?,
            // `SendTakeControls` (Q475) writes the `ScriptControlChange`
            // with `OutPacket` on the `Task` category
            // (`LLClientView.cs` 2948-2964), and the template marks 189
            // `Unencoded` (`message_template.msg` 4266): reliable and
            // plain, the two rules `encode_payload` gives from the message
            // trait. The packet carries no `AgentData`, so there is no
            // session to stamp.
            AvatarPacket::ScriptControlChange(packet) => encode_payload(packet.as_ref())?,
            // `SendScriptQuestion` (Q809) writes the `ScriptQuestion` the
            // same way — `OutPacket` on the `Task` category
            // (`LLClientView.cs` 12498), 188 marked `Unencoded`
            // (`message_template.msg` 4245): reliable and plain, and no
            // `AgentData` block for a session to stamp. The packet's
            // `Experience` group is a second `Single` block in the
            // template and the generated writer emits it after `Data`
            // whatever the experience id is, which is the shape
            // `fixtures/oracle/packet/ScriptQuestion.bin` carries: 70
            // bytes, 60 of body, the last 16 the block.
            AvatarPacket::ScriptQuestion(packet) => encode_payload(packet.as_ref())?,
            // `SendRemoveInventoryItem` (270, Q571d): the sender sets
            // `Header.Zerocoded` on a packet class whose constructor
            // leaves it off, so the template's `Unencoded` is overridden
            // to zero coding, the override the `PreloadSound` arm below
            // takes for the same shape — and the send path keeps the zero
            // coding only when it is not longer and clears the flag
            // otherwise (`LLUDPServer.cs` 774–792). `AgentData.SessionID`
            // is the circuit's own session, which the frame leaves nil,
            // as `RegionInfo` and `EstateAccessList` above. The pin's
            // throttle category is `Asset`, which this circuit does not
            // model, so the task outbox carries it as it carries
            // `CreateUpdate` (Q213, Q683).
            AvatarPacket::RemoveInventoryItem(packet) => {
                let mut stamped = (**packet).clone();
                stamped.agent_data.session_id = self.viewer_session;
                encode_payload(&stamped)?.set_coding(Coding::Zero)
            }
            // `SendClearFollowCamProperties` (160, Q571d's ground detach
            // and Q480c's `llClearCameraParams`): `OutPacket` on
            // the task category, the template marks 160 `Trusted
            // Unencoded` and the packet class sets no header field, so
            // `encode_payload`'s reliable and plain defaults are the
            // wire's. The packet carries no `AgentData`, so there is no
            // session to stamp.
            AvatarPacket::ClearFollowCamProperties(packet) => encode_payload(packet.as_ref())?,
            // `SendGenericMessage` (Q569d) hand-builds the packet: the
            // header is the static `GenericMessageHeader`
            // (`LLClientView.cs` 1258-1263, reliable only — "not doing
            // spec zeroencode on this"), so the template's zero coding for
            // 261 does not apply, as with `InstantMessage` and `BlueBox`
            // above. `AgentData` is the pin's `m_agentId` and
            // `m_sessionId` (1344-1345) — the circuit's own viewer pair —
            // and the transaction id is the pin's `UUID.Zero` (1346). The
            // pin's category is `Task`, which the task outbox models, and
            // the parameter cut at 255 (1377-1378) is the `var1`
            // writer's own. This sender does not go through the packet
            // pool either: it hand-chunks at `LLUDPServer.MAXPAYLOAD` and
            // sends each chunk with `SendUDPPacket` (1380-1407), which the
            // shared splitter now packs for it — the pin's hand-chunk
            // keeps a datagram under `LLUDPServer.MAXPAYLOAD` (1380 flushes
            // when the next block would reach it) and the packing allows
            // 1200 (`Packet.MTU`), and both cut a parameter at 255
            // (`docs/found/Q884.md`).
            AvatarPacket::GenericMessage(packet) => {
                let mut stamped = (**packet).clone();
                stamped.agent_data.agent_id = self.viewer_agent;
                stamped.agent_data.session_id = self.viewer_session;
                encode_payload(&stamped)?.set_coding(Coding::Plain)
            }
            // `SendHealth` writes the `HealthMessage` through `OutPacket`,
            // which is reliable, and the template declares it zerocoded.
            AvatarPacket::Health(health) => {
                encode_payload(&ferroan_protocol::msgs::HealthMessage {
                    health_data: ferroan_protocol::msgs::health_message::HealthData {
                        health: *health,
                    },
                })?
            }
            // `SendSitResponse` writes the reply on the task throttle
            // (3498-3512); the template declares it trusted and zero-coded.
            AvatarPacket::SitResponse(packet) => encode_payload(packet)?,
            // `SendBlueBoxMessage`'s packet is hand-built, and its header
            // sets the reliable flag only — "not doing spec zeroencode on
            // this" (`LLClientView.cs` 1160–1165) — so the template's
            // zerocoding is overridden to plain.
            AvatarPacket::BlueBox(message) => encode_payload(message)?.set_coding(Coding::Plain),
            // `SendInventoryUpdate` writes the `InventoryDescendents`
            // packet reliable through `OutPacket` (2432–2495), and the
            // template declares it zerocoded, so the default
            // `encode_payload` gives is the wire's.
            AvatarPacket::Descendents(packet) => encode_payload(packet.as_ref())?,

            // `SendParcelOverlay` (Q647): the same reliable, zero-coded
            // encoding the arrival path stages with, per 1024-cell chunk.
            AvatarPacket::ParcelOverlay { sequence_id, data } => {
                let mut message = ParcelOverlay::default();
                message.parcel_data.sequence_id = *sequence_id;
                message.parcel_data.data = data.to_vec();
                encode_payload(&message)?
            }
            // `SendParcelDwellReply` (Q654): the frame's answer to the
            // viewer's `ParcelDwellRequest`. The template leaves 219
            // `Trusted Unencoded`, so `encode_payload`'s reliable, plain
            // coding is the wire's, as the capture records.
            AvatarPacket::ParcelDwellReply(packet) => encode_payload(packet)?,
            // `SendParcelInfo` writes the reply through `OutPacket` on
            // the land category (`LLClientView.cs` 3868), which is
            // reliable, and the template marks packet 55 `Zerocoded`, so
            // `encode_payload`'s two default rules both apply as written.
            // The category deviation is `ParcelOverlay`'s: the avatar
            // outbox carries it.
            AvatarPacket::ParcelInfoReply(packet) => encode_payload(packet.as_ref())?,
            // `SendTriggeredSound` is `OutPacket` on the task category, and
            // the generated `SoundTriggerPacket` sets `Header.Reliable`
            // while leaving `Zerocoded` clear, so `encode_payload`'s
            // defaults are the pin's.
            AvatarPacket::TriggeredSound(sound) => encode_payload(sound)?,
            // `SendXferPacket` (Q735) hand-builds the datagram with the
            // flag byte clear — "Xfer control must provide reliabialty"
            // (`LLClientView.cs` 2991–2996) — and writes it on the task
            // category (3037), so the payload is plain coding with the
            // reliable flag off, as `SimStats` above. The frame built the
            // message from the chunk through `xfer::send_xfer_packet`.
            AvatarPacket::Xfer(packet) => encode_payload(packet)?.set_reliable(false),
            // `InitiateDownload` (Q737): `SendInitiateDownload` writes the
            // packet with `OutPacket` on the `Asset` category
            // (`LLClientView.cs` 6074), the packet class sets no header
            // field and the template marks 403 `Unencoded`, so
            // `encode_payload`'s reliable and plain defaults are the
            // wire's — the `0x40` reliable flag and no zero coding the
            // round trip in `fixtures/oracle/packet/InitiateDownload.bin`
            // records. The frame stamped `AgentData.AgentID` with the
            // requesting viewer's agent and there is no session field, so
            // the circuit stamps nothing. The pin's `Asset` category is the one
            // this circuit models for the transfer family alone (Q939), so the
            // task outbox carries it as it carries `CreateUpdate` (Q213, Q683).
            AvatarPacket::InitiateDownload(packet) => encode_payload(packet.as_ref())?,
            // `SendXferRequest` (Q738): the upload's opening ask. The pin
            // forces `Header.Zerocoded = true` (6055) and `OutPacket`s on
            // the `Asset` category (6056); the template marks 156
            // `Zerocoded`, so `encode_payload`'s zero coding and its
            // reliable default are both what the wire carries and nothing is
            // overridden here. The pin's `Asset` category is the one this
            // circuit models for the transfer family alone (Q939), so the task
            // outbox carries it as it carries `InitiateDownload` above.
            AvatarPacket::RequestXfer(packet) => encode_payload(packet)?,
            // `SendConfirmXfer` (Q738): the ack one uploaded packet earned.
            // The pin forces `Header.Zerocoded = true` (6064) where the
            // template marks 19 `Unencoded`, so the coding is overridden
            // here and only here among the three; the reliable flag is
            // `OutPacket`'s, as the template's packet class sets it.
            AvatarPacket::XferConfirm(packet) => encode_payload(packet)?.set_coding(Coding::Zero),
            // `SendAbortXferPacket` (Q738): hand-built, not a packet class.
            // The pin copies a 10-byte header whose first byte is
            // `Helpers.MSG_RELIABLE` and whose last four are `0xff 0xff 0
            // 157`, writes the id at 10 and a zero result at 18, and sends
            // 22 bytes (3040-3059) — which is exactly what the generated
            // `AbortXfer` encodes to, plain coding and the reliable flag
            // `encode_payload`'s default gives.
            AvatarPacket::XferAbort(packet) => encode_payload(packet)?,
            // `SendLandAccessListData` (Q651): `LLClientView.cs` 6916-6917
            // zero-codes the packet and writes it on the task category;
            // the packet class defaults the reliable flag (probed from
            // UtopiaSkye.OpenMetaverse 1.2.9), which is the default
            // `encode_payload` gives, and the template marks 216 zerocoded.
            // This is the one avatar packet whose size depends on stored
            // state. The pin does not drop an oversized reply: the packet
            // class sets `HasVariableBlocks` (libopenmetaverse
            // `_Packets_.cs` 38612), so `OutPacket`'s `SendPacket` splits
            // one whose length plus 20 passes the 1400 MTU
            // (`LLUDPServer.cs` 691-692, 694, 701) into datagrams of at
            // most `Packet.MTU` 1200 (`_Packets_.cs` 693, 38687) — a
            // 56-block bucket or larger leaves the pin as several. The
            // shared splitter gives the same now: 216 carries one
            // Variable section and nothing after it, so it is
            // split-capable and `encode_payload` answers a payload per
            // datagram, each counted on its own. Q651 recorded the
            // divergence and Q884 closes it on both sides: the scene hands the
            // whole stored bucket over now, so what bounds a reply here is the
            // window — a bucket whose datagrams outnumber `MAX_UNACKED` is
            // refused whole with `udp.unacked` and leaves nothing queued — and
            // the stored list's own cap, `MAX_PARCEL_ACCESS` at 65,536 rows,
            // bounds what the scene copies. TB123 and D93 are the full and
            // compressed update parts, not this packet, and `SendPacketData`'s
            // zero-encode catch clears the flag and sends the raw body
            // rather than dropping (`LLUDPServer.cs` 786-793, the clear at
            // 792).
            AvatarPacket::AccessListReply(packet) => encode_payload(packet)?,
            // `SendAttachedSoundGainChange` (`LLClientView.cs` 3341–3348)
            // is `OutPacket` on the same task category and sets no header
            // field either, so the generated packet's defaults are the
            // wire's and `encode_payload` needs no override.
            AvatarPacket::AttachedSoundGainChange(change) => encode_payload(change)?,
            // `SendPlayAttachedSound` (`LLClientView.cs` 3306–3318, Q613):
            // the same task category and no header field set either, so
            // the generated packet's defaults are the wire's — reliable
            // and not zero-coded, as the template's `Medium 13 Trusted
            // Unencoded` and the capture's flag byte 64 record.
            AvatarPacket::AttachedSound(sound) => encode_payload(sound)?,
            // `SendPreLoadSound` (`LLClientView.cs` 3291–3304, Q613): the
            // sender sets `Header.Zerocoded` (3302), the one header field
            // of the four sound senders it touches. The send path keeps
            // the zero coding only when it is not longer and clears the
            // flag otherwise (`LLUDPServer.cs` 774–792), so the circuit
            // asks for `Coding::Zero` and `build_raw` decides, as the
            // `ForceObjectSelect` arm below does — and the capture
            // `fixtures/oracle/packet/PreloadSound.bin` carries flag 64,
            // the cleared bit, on a UUID payload the coding does not help.
            AvatarPacket::PreloadSound(sound) => encode_payload(sound)?.set_coding(Coding::Zero),

            // `SendForceClientSelectObjects` (Q705): one chunk of the forced
            // local ids, `LLClientView.cs` 6920-6962. The pin sets
            // `Header.Zerocoded` on every chunk (6959) and never clears the
            // reliable bit the constructed header carries, which
            // `SendPacketData` reads out of the flag byte to install
            // `ResendUnacked` (820-821); `encode_payload`'s default
            // `reliable: true` is that bit. It keeps the zero coding only
            // when it is not longer (`LLUDPServer.cs` 774-783), so the
            // circuit zero-codes as the terse update does (1520-1521) and
            // `build_raw` clears the flag when coding does not help.
            AvatarPacket::ForceObjectSelect {
                reset_list,
                local_ids,
            } => {
                let mut message = ForceObjectSelect::default();
                message.header.reset_list = *reset_list;
                message.data = local_ids
                    .iter()
                    .map(|local_id| force_object_select::Data {
                        local_id: *local_id,
                    })
                    .collect();
                encode_payload(&message)?.set_coding(Coding::Zero)
            }
            // `SendLandObjectOwners` (Q655) ends with
            // `OutPacket(pack, ThrottleOutPacketType.Task)`
            // (`LLClientView.cs` 7006) after setting
            // `pack.Header.Zerocoded = true` (7005), and the template marks
            // 57 `Trusted Zerocoded`, so `encode_payload`'s two rules both
            // apply as written. The packet carries no AgentData, so there
            // is no session for this side to stamp.
            AvatarPacket::ParcelObjectOwners(packet) => encode_payload(packet)?,
            // `SendSetFollowCamProperties` (Q480c) ends with
            // `OutPacket(packet, ThrottleOutPacketType.Task)`
            // (`LLClientView.cs` 13120) and the template marks 159
            // `Trusted Unencoded` (`message_template.msg` 3632), so
            // `encode_payload`'s two rules both apply as written and the
            // repeated `CameraProperty` block goes out under the one-byte
            // count the template's `Variable` block gives it. The packet
            // carries no AgentData, so there is no session for this side
            // to stamp. Its clearer, 160, is the same shape with the count
            // gone and an arm further up, where Q571d's ground detach put
            // it: `OutPacket` on the `Task` category (13127), 160 marked
            // `Trusted Unencoded` (3646).
            AvatarPacket::SetFollowCamProperties(packet) => encode_payload(packet.as_ref())?,
            // `SendViewerTime` (Q569e) sets both header fields by hand over
            // a packet class the template marks `Trusted Unencoded`
            // (`message_template.msg` 3406): `Header.Reliable = false`
            // (`LLClientView.cs` 3362) and `Header.Zerocoded = true`
            // (3363), then `OutPacket(viewertime,
            // ThrottleOutPacketType.Task)` (3364). So this arm overrides
            // both of `encode_payload`'s two rules — the template's
            // `Unencoded` would answer plain coding and its `Trusted` a
            // reliable packet — and the override is the pin's own and not a
            // guess: the flag byte carries `MSG_RELIABLE` and the zero-code
            // bit and nothing else decides either. An unreliable packet
            // takes no retry slot, so `send_payload` skips both the
            // reliable-room check and the unacked insert, and the task
            // bucket drips it as the pin's `Task` category does. The packet
            // carries no AgentData, so there is no session to stamp.
            AvatarPacket::ViewerTime(packet) => encode_payload(packet.as_ref())?
                .set_coding(Coding::Zero)
                .set_reliable(false),
            // `SendAdminResponse` (Q858) answers this viewer's own
            // `RequestGodlikePowers` with the (258), written through
            // `OutPacket` on the `Task` category
            // (`LLClientView.cs` 3523) and marked `Trusted Unencoded`
            // (`message_template.msg` 5727), so `encode_payload`'s two
            // rules give the wire's bytes. The level is the region's
            // `(uint)m_viewergodlevel` (`GodController.cs` 219) and 3520's
            // `(byte)AdminLevel` narrows it to the packet's one `GodLevel`
            // field; the two ids are the client view's own (3517-3518) and
            // the token is the `UUID.Zero` both callers of
            // `SendAdminResponse` pass (`GodController.cs` 210, 219).
            AvatarPacket::GrantGodlikePowers(level) => {
                let mut message = ferroan_protocol::msgs::GrantGodlikePowers::default();
                message.agent_data.agent_id = self.viewer_agent;
                message.agent_data.session_id = self.viewer_session;
                message.grant_data.god_level = *level as u8;
                message.grant_data.token = uuid::Uuid::nil();
                encode_payload(&message)?
            }
            // `SendLoadURL` (Q368) ends with `OutPacket(loadURL,
            // ThrottleOutPacketType.Task)` (`LLClientView.cs` 3256) and the
            // template marks 194 `Trusted Unencoded`
            // (`message_template.msg` 4353), with the packet class setting
            // no header field, so `encode_payload`'s two rules both apply as
            // written. The packet carries no AgentData, so there is no
            // session for this side to stamp.
            AvatarPacket::LoadURL(packet) => encode_payload(packet.as_ref())?,
            // `SendDialog` (3259-3289) and `SendTextBoxRequest`
            // (13455-13484) both end with `OutPacket(dialog,
            // ThrottleOutPacketType.Task)` and the template marks 190
            // `Trusted Zerocoded` (`message_template.msg` 4279), which the
            // packet class carries, so `encode_payload` answers the wire's
            // zero coding and a reliable packet. The two `Variable` blocks
            // go out under their one-byte counts, the labels cut at 24 and
            // the text box's one marker at 255 as the frame's own builders
            // cut them. The packet carries no AgentData, so there is no
            // session for this side to stamp.
            AvatarPacket::ScriptDialog(packet) => encode_payload(packet.as_ref())?,
            // `SendScriptTeleportRequest` (Q368) sets
            // `packet.Header.Zerocoded = true` by hand
            // (`LLClientView.cs` 3874) over a template that marks 195
            // `Trusted Unencoded` (`message_template.msg` 4371), then
            // `OutPacket(packet, ThrottleOutPacketType.Task)` (3881). So
            // this arm overrides `encode_payload`'s coding rule alone — the
            // pin's own and not a guess, and the same override the
            // `ViewerTime` arm above takes for the other half of its header
            // — and leaves the reliability the template's `Trusted` gives
            // it. Options 3 sends no block at all and the others send one,
            // both under the one-byte count. The packet carries no AgentData,
            // so there is no session for this side to stamp.
            AvatarPacket::ScriptTeleportRequest(packet) => {
                encode_payload(packet.as_ref())?.set_coding(Coding::Zero)
            }
            // `SendViewerEffect` (Q865, `LLClientView.cs` 3367-3378) ends
            // with `OutPacket(packet, ThrottleOutPacketType.Task)` (3377)
            // and sets no header field, and the template marks 17
            // `NotTrusted Zerocoded` (`message_template.msg` 8488), which
            // the generated packet carries — so `encode_payload`'s two rules
            // both apply as written and the task outbox carries it. The
            // packet's `AgentData` is the one field the pin does not fill:
            // both assignments are commented out (3371-3372), the frame
            // builds the packet fresh and this side stamps no session, so
            // the two UUIDs go out zero.
            //
            // A long effect list leaves the pin as several datagrams: the
            // `Effect` block is the packet's variable block, the two-argument
            // `OutPacket` asks for automatic splitting (`LLClientView.cs`
            // 12901) and `LLUDPServer.SendPacket` (691-694) writes one whose
            // `HasVariableBlocks` length plus 20 passes the 1400 MTU as
            // several datagrams of at most `Packet.MTU` 1200. The shared
            // splitter gives the same now: 17 carries one Variable section
            // and nothing after it, so it is split-capable and
            // `encode_payload` answers a payload per datagram, each
            // datagram's section under its own 255 count byte. Q865 recorded
            // this crate's refusal of a long list as a divergence and Q884
            // closes it, as it does for the `AccessListReply` arm above;
            // what still refuses is what no split carries — a fixed part at
            // the split size, a section or a message past the split budget —
            // and that refusal is the serve loop's central `continue`, with
            // `encode_payload`'s readout and the batch behind it kept.
            AvatarPacket::ViewerEffect(packet) => encode_payload(packet.as_ref())?,
            // `SendTaskInventory` (Q856, P5.103): the prim's task inventory.
            // C# does not build a packet class for it. It copies a
            // hand-written ten-byte header whose first byte is
            // `Helpers.MSG_RELIABLE` and whose last four are
            // `0xff 0xff 1 34` — 290, the message this template carries —
            // then the task id at 10, the serial at 26, the name's length at
            // 28 and the name at 29, and sends 29 plus that length
            // (`LLClientView.cs` 2964-2988). The header's own comment records
            // the coding: "//| Helpers.MSG_ZEROCODED, not doing spec
            // zeroencode on this". The generated `ReplyTaskInventory` encodes
            // to those same bytes with plain coding and the reliable flag
            // `encode_payload`'s default gives, so only the coding is
            // overridden here, against the template's `Zerocoded`. The pin
            // writes it on the `Task` category (2987), which this circuit
            // models, so the task outbox carries it as it carries the rest.
            // The packet carries no `AgentData`, so there is no session to
            // stamp.
            AvatarPacket::ReplyTaskInventory(packet) => {
                encode_payload(packet.as_ref())?.set_coding(Coding::Plain)
            }
            // `SendAsset` and `SendAssetNotFound` (Q939, `LLClientView.cs`
            // 3740-3758, 3810-3821): the answer a `TransferRequest` (153) earns
            // when a viewer opens a notecard or a script. The template marks 154
            // `Zerocoded` and the pin sets `Header.Zerocoded = true` at 3757 and
            // 3819, which is `encode_payload`'s own default for a `Zerocoded`
            // message, so this arm forces nothing. The pin writes it on the
            // `Asset` category (3758, 3820), which [`avatar_bucket`]
            // routes to `pending_asset` and [`Self::drain_asset`] spends the
            // ASSET bucket on: the category is the one figure of the family the
            // wire does not carry, and it is the one that says what rate a
            // viewer advertising `Task` and `Asset` differently is served its
            // answer at (Q939). The packet carries no `AgentData`, so there is
            // no session to stamp.
            AvatarPacket::TransferInfo(packet) => encode_payload(packet.as_ref())?,
            // One chunk of an asset (3779-3806), and one feed entry per chunk —
            // the pin's own shape, one `OutPacket` per chunk at 3769 and 3802,
            // and the shape `AvatarPacket::Xfer` already uses. Those two write
            // on the `Asset` category too, so a chunk joins the header's bucket
            // and leaves on it, one datagram at a time as below.
            //
            // The template marks 17 `Unencoded` while the pin sets
            // `Header.Zerocoded = true` at 3768 and 3801, so the coding is
            // overridden to zero here. One entry is one datagram at 600 bytes of
            // data, well inside `MAX_DATAGRAM`, so nothing splits and the override
            // writes a single flags byte.
            //
            // Keeping one chunk per entry is what makes the reliable window the
            // bound rather than a stall: the hold above is all-or-nothing per
            // message and `bucket_room` cannot exceed `MAX_UNACKED`, 256, so a
            // single entry carrying a run of 257 chunks or more would never be
            // admitted and would take every packet behind it with it.
            AvatarPacket::TransferPacket(packet) => {
                encode_payload(packet.as_ref())?.set_coding(Coding::Zero)
            }
        })
    }

    fn answer_cached_texture(
        &mut self,
        expect: &CircuitExpect,
        packet: &IncomingPacket,
    ) -> Result<(), CircuitError> {
        let Some(snapshot) = self.bake.clone() else {
            return Ok(());
        };
        let Ok(request) = packet.decode::<AgentCachedTexture>() else {
            return Ok(());
        };
        let queries: Vec<(Uuid, u8)> = request
            .wearable_data
            .iter()
            .map(|block| (block.id, block.texture_index))
            .collect();
        let message = cached_texture_response(
            expect.agent_id,
            expect.session_id,
            request.agent_data.serial_num,
            snapshot.cache.as_deref(),
            &queries,
        );
        // `OutPacket` splits a variable-block reply that does not fit one
        // datagram, and the shared splitter gives it the same now. A reply that
        // does not become datagrams is refused and the circuit stays up, as a
        // reply past `udp.datagram` was.
        match self.enqueue_forced_zerocode(&message) {
            Err(CircuitError::TooLarge) | Err(CircuitError::Split(_)) => Ok(()),
            other => other,
        }
    }

    /// `GroupsModule.OnAgentDataUpdateRequest`: with the groups module loaded,
    /// answer the viewer with the agent's active group through
    /// `SendAgentGroupDataUpdate`. The shipped configuration leaves the module
    /// unregistered and the frame answers [`SceneReply::Missing`], so the
    /// circuit sends nothing. A request for another agent is ignored; the
    /// packet ids were already checked, so this is the same-agent guard of
    /// `GroupsModule.cs` 310–321 kept for the frame's own filter.
    ///
    /// The bridge runs on a spawned task, never on this circuit's loop: the
    /// frame's answer waits on a remote `GETMEMBERSHIP` POST and an account
    /// POST with 30 s timeouts each. C# queues the handler the same way —
    /// `LLClientView.cs` 8568 registers it async and `ProcessPacketMethod`
    /// 795–806 runs it on the client's `m_asyncPacketProcess` job queue — so
    /// the packet loop keeps answering pings, resends, ACKs and `AgentUpdate`s
    /// while the lookups run. A finished answer returns on the bounded channel
    /// the serve loop reads, and [`Self::send_agent_data_update`] queues the
    /// 387. Past `client.group-updates` bridges in flight the request is
    /// dropped with a readout and that 386 gets no 387; an answer past a full
    /// channel is dropped with the same readout. C#'s job queue holds 5000
    /// jobs per client and drops past that (`JobEngine.cs` 66, 182–215); one
    /// Ferroan bridge holds two HTTP calls, so the per-circuit cap is much
    /// tighter.
    fn request_agent_data_update(
        &mut self,
        expect: &CircuitExpect,
        request: &AgentDataUpdateRequest,
    ) -> Result<(), CircuitError> {
        if !same_agent(
            request.agent_data.agent_id,
            request.agent_data.session_id,
            expect,
        ) {
            return Ok(());
        }
        let Some(scene) = self.login_scene.clone() else {
            return Ok(());
        };
        let Some(group) = self.group.clone() else {
            return Ok(());
        };
        let waiting = group.inflight.fetch_add(1, Ordering::AcqRel);
        if waiting >= MAX_GROUP_UPDATES {
            group.inflight.fetch_sub(1, Ordering::AcqRel);
            ferroan_diag::drop_bound(
                ferroan_diag::CLIENT_GROUP_UPDATES,
                Kind::Hard,
                MAX_GROUP_UPDATES as u64,
                waiting as u64 + 1,
                "groups",
            );
            return Ok(());
        }
        let agent = expect.agent_id;
        tokio::spawn(async move {
            // A closed circuit is not answered for; its serve loop has gone.
            if !group.tx.is_closed()
                && let Ok(SceneReply::AgentDataUpdate(data)) =
                    scene(agent, SceneCall::AgentDataUpdateRequest)
                        .reply()
                        .await
            {
                match group.tx.try_send(data) {
                    Ok(()) => {}
                    // The serve loop has stopped draining the channel.
                    Err(mpsc::error::TrySendError::Full(_)) => {
                        ferroan_diag::drop_bound(
                            ferroan_diag::CLIENT_GROUP_UPDATES,
                            Kind::Hard,
                            MAX_GROUP_UPDATES as u64,
                            MAX_GROUP_UPDATES as u64 + 1,
                            "groups",
                        );
                    }
                    Err(mpsc::error::TrySendError::Closed(_)) => {}
                }
            }
            group.inflight.fetch_sub(1, Ordering::AcqRel);
        });
        Ok(())
    }

    /// Build the 387 for a finished bridge answer and queue it on the task
    /// category; the serve loop's channel arm calls this.
    /// `LLClientView.SendAgentDataUpdate` 3162–3180 ends
    /// `OutPacket(sendAgentDataUpdate, ThrottleOutPacketType.Task)`. A reply
    /// that does not become datagrams is refused and the circuit stays up, as a
    /// reply past `udp.datagram` was; 387 is far below either bound.
    fn send_agent_data_update(
        &mut self,
        expect: &CircuitExpect,
        data: SceneAgentData,
    ) -> Result<(), CircuitError> {
        let mut reply = AgentDataUpdate::default();
        reply.agent_data.agent_id = expect.agent_id;
        // `LLClientView.SendAgentDataUpdate` sends the names through
        // `StringToBytes256`; the 255 byte cap keeps the reply inside one
        // datagram.
        reply.agent_data.first_name = string_to_bytes(&data.first_name, 255);
        reply.agent_data.last_name = string_to_bytes(&data.last_name, 255);
        reply.agent_data.group_title = string_to_bytes(&data.group_title, 255);
        reply.agent_data.group_name = string_to_bytes(&data.group_name, 255);
        reply.agent_data.active_group_id = data.active_group_id;
        reply.agent_data.group_powers = data.group_powers;
        // `LLClientView.SendAgentDataUpdate` 3164-3168 writes the cache before it
        // builds the packet, under `if (agentid.Equals(m_agentId))`, and every
        // reply this circuit sends carries its own agent, so the guard is
        // inherent and the write is not conditional on the packet going out
        // (Q762). The frame holds no client to store the word on, so the post
        // carries it there: the cap's zero-id fallback at `BunchOfCaps.cs` 2210
        // reads it back and makes no service call for it, which is the whole
        // point — a store read that changes between two 387s changes what the
        // cap answers only once this circuit has sent another.
        //
        // The post is *held*, not fired and forgotten (Q762). The pin's write is
        // a field assignment inside the same method as the packet build, so the
        // viewer cannot hold a group the session does not; here the write crosses
        // a queue that can be full, and a one-shot post that dropped its refusal
        // left exactly that gap — the (387) went out carrying the new group while
        // the cap's fallback kept reading the old one, and nothing ever retried.
        // [`Self::forward_active_group`] keeps the latest value and
        // [`Self::flush_motion`] posts it again on the next pass.
        self.forward_active_group(expect.agent_id, data.active_group_id);
        if let Err(error) = self.enqueue_task(&reply)
            && !matches!(error, CircuitError::TooLarge | CircuitError::Split(_))
        {
            return Err(error);
        }
        Ok(())
    }

    /// `SendNameReply` queues on the task category. Past
    /// `region.name-replies` waiting task packets the reply is dropped.
    fn enqueue_name(&mut self, id: Uuid, name: &UserName) -> Result<(), CircuitError> {
        if self.pending_task.len() >= MAX_NAME_REPLIES {
            ferroan_diag::drop_bound(
                ferroan_diag::REGION_NAME_REPLIES,
                Kind::Hard,
                MAX_NAME_REPLIES as u64,
                self.pending_task.len() as u64 + 1,
                "names",
            );
            return Ok(());
        }
        self.enqueue_task(&crate::names::name_reply(id, name))
    }

    /// `HandleMapBlockRequest` (`LLClientView.cs` 10693-10698) into
    /// `RequestMapBlocks` (`WorldMapModule.cs` 911-984). The queue belongs to
    /// the region's world map, so a second circuit for one agent shares it, and
    /// nothing is sent here: the worker answers on its own pass.
    fn request_map_blocks(&mut self, request: &MapBlockRequest) {
        let Some(map_blocks) = self.map_blocks.as_mut() else {
            return;
        };
        let data = MapBlockRequestData {
            min_x: request.position_data.min_x,
            max_x: request.position_data.max_x,
            min_y: request.position_data.min_y,
            max_y: request.position_data.max_y,
            flags: request.agent_data.flags,
        };
        map_blocks.request(data);
    }

    /// `HandleMapNameRequest` (`LLClientView.cs` 10700-10707) into
    /// `OnMapNameRequestHandler` (`MapSearchModule.cs` 96-163). The queue and
    /// the grid call belong to the region's world map, so nothing is sent
    /// here: the name worker answers on its own pass. The name field's raw
    /// bytes ride the request; the region-name substitution for an empty
    /// field is the world map's, which holds the region's name.
    fn request_map_name(&mut self, request: &MapNameRequest) {
        let Some(map_blocks) = self.map_blocks.as_mut() else {
            return;
        };
        map_blocks.request_name(&request.name_data.name, request.agent_data.flags);
    }

    /// `LLClientView.HandleUUIDNameRequest`: ignored while the avatar is on
    /// its way to another region, otherwise one lookup per block.
    fn request_names(&mut self, packet: &IncomingPacket) -> Result<(), CircuitError> {
        let Some(names) = self.names.clone() else {
            return Ok(());
        };
        if self.in_transit {
            return Ok(());
        }
        let Ok(request) = packet.decode::<UUIDNameRequest>() else {
            return Ok(());
        };
        for block in &request.uuid_name_block {
            if let Requested::Answered(name) = names.request(block.id) {
                self.enqueue_name(block.id, &name)?;
            }
        }
        Ok(())
    }
    async fn send_ping(
        &mut self,
        sock: &impl DatagramIo,
        peer: SocketAddr,
    ) -> Result<(), CircuitError> {
        if !self.unacked.is_empty() {
            self.last_oldest = self.unacked.oldest_or(self.last_oldest);
        }
        let ping = StartPingCheck {
            ping_id: start_ping_check::PingID {
                ping_id: self.ping_sequence,
                oldest_unacked: self.unacked.oldest_or(self.last_oldest),
            },
        };
        self.ping_sequence = self.ping_sequence.wrapping_add(1);
        self.send_message(sock, peer, &ping, false).await?;
        self.last_ping = Some(Instant::now());
        Ok(())
    }
    /// One message, one datagram per split the pin makes for it, each leaving
    /// through [`Self::send_payload`] on its own: its own sequence, its own
    /// throttle charge and its own slot in the reliable window, as
    /// `SendPacketData` counts each datagram `SendPacket` split and enqueued
    /// (`LLUDPServer.cs` 691-706, 763-830).
    ///
    /// The window is checked once for the message and not between its
    /// datagrams, so a viewer that stopped acknowledging refuses the message
    /// whole instead of leaving its first datagrams on the wire — the property
    /// one datagram per message had before the split (`docs/found/Q884.md`).
    async fn send_message<M: Msg>(
        &mut self,
        sock: &impl DatagramIo,
        to: SocketAddr,
        message: &M,
        reliable: bool,
    ) -> Result<(), CircuitError> {
        let payloads: Vec<Payload> = encode_payload(message)?.into_iter().collect();
        if reliable {
            self.check_reliable_room_for(payloads.len())?;
        }
        for payload in payloads {
            self.send_payload(sock, to, payload, reliable).await?;
        }
        Ok(())
    }

    /// The reliable window can hold `count` more datagrams, or reports
    /// `udp.unacked` and refuses. [`Self::send_payload`] checks the window for
    /// one datagram; this is the same check for a whole message, which has to
    /// leave all of its datagrams or none.
    fn check_reliable_room_for(&self, count: usize) -> Result<(), CircuitError> {
        let held = self.unacked.len();
        if held + count > MAX_UNACKED {
            ferroan_diag::observe(UDP_UNACKED, MAX_UNACKED as u64, held as u64, "udp");
            ferroan_diag::refuse(
                UDP_UNACKED,
                Kind::Soft,
                MAX_UNACKED as u64,
                held as u64,
                "udp",
            );
            return Err(CircuitError::TooManyUnacked(held));
        }
        Ok(())
    }

    /// The datagrams the task outbox and the reliable window can still hold.
    /// Every queued datagram takes a window slot when it leaves, so the
    /// outbox is admitted only as far as the window can carry it and the two
    /// are counted together against `udp.unacked`.
    fn task_room(&self) -> usize {
        MAX_UNACKED.saturating_sub(self.pending_task.len() + self.unacked.len())
    }

    /// The datagrams the land bucket and the reliable window can still hold.
    ///
    /// `pending_land` is a queue of its own that [`Self::drain_land`] empties on
    /// the ack gate and the LAND budget, so what it holds is a window
    /// commitment exactly as the outbox's is, and a producer that does not count
    /// it grows the bucket past the window: the dwell replies a region queues
    /// for the avatar join it, and with the drain stalled on an ack backlog they
    /// accumulated 4,096 datagrams against a 256 window while the outstanding
    /// count stayed at 51 (Q884). This is the subtraction
    /// [`Self::take_terrain_patches`] already made for the frame's terrain.
    fn land_room(&self) -> usize {
        MAX_UNACKED.saturating_sub(self.pending_land.len() + self.unacked.len())
    }

    /// The datagrams the asset bucket and the reliable window can still hold.
    ///
    /// The subtraction [`Self::task_room`] makes for the task outbox and
    /// [`Self::land_room`] for the land bucket, on the queue a transfer answer
    /// joins. [`Self::drain_asset`] empties it on the ack gate and the ASSET
    /// budget, so what it holds is a window commitment exactly as theirs is, and
    /// a producer that did not count it would grow the bucket past the window.
    fn asset_room(&self) -> usize {
        MAX_UNACKED.saturating_sub(self.pending_asset.len() + self.unacked.len())
    }

    /// The room the bucket a message joins still has, which is the one its
    /// whole message is admitted against: the land bucket for the dwell reply
    /// the pin writes on the Land category, the asset bucket for a transfer
    /// answer the pin writes on the Asset category, the task outbox for
    /// everything else (Q884, Q939).
    fn bucket_room(&self, bucket: AvatarBucket) -> usize {
        match bucket {
            AvatarBucket::Land => self.land_room(),
            AvatarBucket::Asset => self.asset_room(),
            AvatarBucket::Task => self.task_room(),
        }
    }

    /// Which bound, if any, stops the task outbox taking a message that leaves
    /// as `count` datagrams.
    ///
    /// The reliable window is one bound for the whole message, so a message the
    /// pin splits joins the outbox whole or is refused whole: one free slot must
    /// not admit an entire split reply, which is how a four-datagram estate
    /// reply came to spend four window slots (Q884).
    ///
    /// The outbox's own depth is the second, and it is checked first because it
    /// does not depend on the window. A message that leaves as one datagram is
    /// admitted whatever room the window leaves, because that is the entry the
    /// window's own sends already account for slot by slot and it is what every
    /// caller of this path sent before the split: refusing it there would drop
    /// the local teleport a task backlog is queued behind, which
    /// [`Self::send_payload`] and the teleport bound both keep. That bypass is
    /// exactly why the outbox needs a bound of its own — while the task throttle
    /// stalls and [`Self::drain_task`] puts the head back, those replies
    /// accumulated past every bound with no readout (Q884).
    fn admits_whole(&self, count: usize) -> Result<(), OutboxBound> {
        if self.pending_task.len() + count > MAX_TASK_OUTBOX {
            return Err(OutboxBound::Depth);
        }
        if count > 1 && count > self.task_room() {
            return Err(OutboxBound::Window);
        }
        Ok(())
    }

    /// The readout for a message the outbox refused whole. The window reports
    /// the slots already held, as [`Self::check_reliable_room_for`] reports
    /// them, and the outbox reports the datagrams already queued; either way
    /// the message leaves nothing queued, which is the policy the direct
    /// reliable send already follows (Q884).
    fn refuse_whole_message(&self, bound: OutboxBound) {
        match bound {
            OutboxBound::Window => {
                let held = (self.pending_task.len() + self.unacked.len()) as u64;
                ferroan_diag::observe(UDP_UNACKED, MAX_UNACKED as u64, held, "udp");
                ferroan_diag::refuse(UDP_UNACKED, Kind::Soft, MAX_UNACKED as u64, held, "udp");
            }
            OutboxBound::Depth => {
                let queued = self.pending_task.len() as u64;
                ferroan_diag::refuse(
                    UDP_TASK_OUTBOX,
                    Kind::Hard,
                    MAX_TASK_OUTBOX as u64,
                    queued,
                    "udp",
                );
            }
        }
    }

    /// The readout for a message the land bucket refused whole. The bucket is
    /// the land bucket's own bound and not the outbox's, so this reports
    /// `udp.land-admission` and not either of [`Self::refuse_whole_message`]'s
    /// two: the two buckets are deliberately not pooled, a writer refuses
    /// against the one it joins, and the message leaves nothing queued as it
    /// does there. The observed value is the bucket and the unacknowledged set
    /// together, the quantity the bound is stated over (Q884).
    fn refuse_land_message(&self) {
        let queued = (self.pending_land.len() + self.unacked.len()) as u64;
        ferroan_diag::refuse(
            UDP_LAND_ADMISSION,
            Kind::Soft,
            MAX_UNACKED as u64,
            queued,
            "udp",
        );
    }

    fn check_reliable_room(&self) -> Result<(), CircuitError> {
        if self.unacked.len() >= MAX_UNACKED {
            let count = self.unacked.len() as u64;
            ferroan_diag::observe(UDP_UNACKED, MAX_UNACKED as u64, count, "udp");
            ferroan_diag::refuse(UDP_UNACKED, Kind::Soft, MAX_UNACKED as u64, count, "udp");
            return Err(CircuitError::TooManyUnacked(self.unacked.len()));
        }
        Ok(())
    }

    async fn send_payload(
        &mut self,
        sock: &impl DatagramIo,
        to: SocketAddr,
        payload: Payload,
        reliable: bool,
    ) -> Result<(), CircuitError> {
        if reliable {
            self.check_reliable_room()?;
        }
        let seq = self.sequence.take();
        let bytes = wire(&payload, seq, reliable, false);
        // Like OpenSimUDPBase, retain the listener after a peer send error.
        // Reliable packets still enter the retry window when sending fails.
        let _ = sock.send_to(&bytes, to).await;
        if reliable {
            self.unacked
                .insert_until_ack(seq, payload, Instant::now().into_std())
                .map_err(|error| CircuitError::TooManyUnacked(error.count))?;
            self.publish_unacked();
        }
        Ok(())
    }
    async fn immediate_ack(sock: &impl DatagramIo, to: SocketAddr, sequence: u32) {
        let ack = PacketAck {
            omitted_trailing_blocks: 0,
            packets: vec![packet_ack::Packets { id: sequence }],
        };
        let mut bytes = Vec::new();
        // SendAckImmediate bypasses CurrentSequence: the default header is zero.
        // The list holds the one sequence this ack answers, so the generated
        // body cannot reach the 255 count byte. Were a template change to make
        // that reachable, the ack is dropped rather than sent with a wrapped
        // count, and the viewer resends `UseCircuitCode` until it is answered.
        if packet::build_packet(&ack, 0, false, false, &[], &mut bytes).is_err() {
            return;
        }
        let _ = sock.send_to(&bytes, to).await;
    }
    async fn send_disable(
        &mut self,
        sock: &impl DatagramIo,
        to: SocketAddr,
    ) -> Result<(), CircuitError> {
        self.send_message(sock, to, &DisableSimulator::default(), true)
            .await
    }
    async fn send_kick(
        &mut self,
        sock: &impl DatagramIo,
        to: SocketAddr,
        expect: &CircuitExpect,
        reason: &str,
    ) -> Result<(), CircuitError> {
        // Scene.Kick sets TargetIP and TargetPort to 0. The historical capture's
        // loopback address is not what the pin writes. The pin sends this at once
        // and then sleeps 500 ms so the close that follows does not drop it from
        // the queue (LLClientView.cs 708–712); `send_message` puts it on the wire
        // here and registers it for resend, so a Ferroan close needs no sleep.
        let mut kick = KickUser::default();
        kick.user_info.agent_id = expect.agent_id;
        kick.user_info.session_id = expect.session_id;
        kick.user_info.reason = ferroan_protocol::str_field(reason);
        self.send_message(sock, to, &kick, true).await
    }
    async fn finish_close(
        &mut self,
        sock: &impl DatagramIo,
        expect: &CircuitExpect,
        kind: CircuitStop,
    ) -> Result<(), CircuitError> {
        self.wearables_due.clear();
        self.bake = None;
        if let Some(peer) = self.peer {
            match kind {
                CircuitStop::Shutdown => {
                    self.send_kick(sock, peer, expect, "The simulator is going down.")
                        .await?;
                    self.send_disable(sock, peer).await?;
                }
                CircuitStop::Kick(reason) => {
                    self.send_kick(sock, peer, expect, reason).await?;
                }
                CircuitStop::Disable => {
                    self.send_disable(sock, peer).await?;
                }
                CircuitStop::Quiet => {}
            }
        }
        Err(CircuitError::Closed)
    }
    async fn flush_acks(
        &mut self,
        sock: &impl DatagramIo,
        to: SocketAddr,
    ) -> Result<(), CircuitError> {
        while !self.pending_acks.is_empty() {
            let n = self.pending_acks.len().min(ACKS_PER_PACKET);
            let ack = PacketAck {
                omitted_trailing_blocks: 0,
                packets: self
                    .pending_acks
                    .drain(..n)
                    .map(|id| packet_ack::Packets { id })
                    .collect(),
            };
            self.send_message(sock, to, &ack, false).await?;
        }
        self.ack_at = Instant::now() + ACK_INTERVAL;
        Ok(())
    }
    async fn handle(
        &mut self,
        sock: &impl DatagramIo,
        from: SocketAddr,
        expect: &CircuitExpect,
        packet: &IncomingPacket,
        wire_len: usize,
    ) -> Result<bool, CircuitError> {
        if self.peer.is_some_and(|peer| peer != from) {
            // SendAckImmediate answers UseCircuitCode before HandleUseCircuitCode
            // decides whether this endpoint may replace the mapped client.
            // The serve loop also keeps the datagram for the next serve: an ACK
            // alone would stop a reliable viewer from resending it.
            if packet.id == UseCircuitCode::ID {
                Self::immediate_ack(sock, from, packet.sequence).await;
            }
            return Ok(false);
        }
        if self.peer.is_none() {
            if packet.id != UseCircuitCode::ID {
                return Ok(false);
            }
            Self::immediate_ack(sock, from, packet.sequence).await;
            let Ok(code) = packet.decode::<UseCircuitCode>() else {
                return Ok(false);
            };
            if code.circuit_code.code != expect.circuit_code
                || !same_agent(code.circuit_code.id, code.circuit_code.session_id, expect)
            {
                return Ok(false);
            }
            self.peer = Some(from);
            // Q374a: record the viewer's circuit address for the region to carry
            // into the scene at the arrival seat. The lease is replaced when a
            // child re-opens the circuit from another endpoint and removed when
            // this serve ends.
            if let Some(board) = &self.peers {
                self.viewer_peer_lease = Some(board.publish(expect.agent_id, from));
            }
            self.seat_bake(expect);
            if let Some((hub, name)) = self.pending_chat.take() {
                self.chat = Some(hub.seat(expect.agent_id, name));
            }
            // A server-initiated teleport needs the opened peer to send on,
            // so the seat takes here too, the way the chat seat does. A
            // command the frame queued before this instant finds no seat and
            // the hub's deliver answers false; C#'s equivalent window — a
            // presence with no `ControllingClient` — answers silently as well
            // (`EntityTransferModule.TeleportHome` 1702-1709).
            if let Some(hub) = self.pending_hub.take() {
                self.teleport_seat = Some(hub.seat(expect.agent_id));
            }
            self.last_received = Instant::now();
            if let Some(connected) = self.connection_opened.take() {
                let _ = connected.send(());
            }
            if packet.reliable() {
                self.recent.note(packet.sequence);
            }
            let handshake = self
                .handshake
                .build(self.handshake.estate_owner == expect.agent_id, false);
            self.send_message(sock, from, &handshake, true).await?;
            return Ok(false);
        }
        // C# refreshes the mapped endpoint's inactivity clock before ID
        // validation, then validates agent/session IDs before applying ACKs.
        self.last_received = Instant::now();
        if !self.return_wait
            && self
                .return_slot
                .as_ref()
                .is_some_and(|slot| !slot.is_child())
        {
            self.return_started = false;
        }
        // Height callbacks remain planned. Arrival's circuit-code gate is
        // applied in the movement callback after normal ACK handling.
        if !valid_packet_ids(packet, expect) {
            return Ok(false);
        }
        self.unacked.acknowledge(packet.acks.iter().copied());
        if packet.id == PacketAck::ID
            && let Ok(ack) = packet.decode::<PacketAck>()
        {
            self.unacked
                .acknowledge(ack.packets.iter().map(|block| block.id));
        }
        self.publish_unacked();
        if packet.id == PacketAck::ID {
            return Ok(false);
        }
        if packet.reliable() {
            if self.pending_acks.len() == MAX_PENDING_ACKS {
                self.pending_acks.pop_front();
            }
            self.pending_acks.push_back(packet.sequence);
            self.bytes_since_ack = self.bytes_since_ack.saturating_add(wire_len);
            if self.bytes_since_ack > packet::MTU * 2 {
                self.bytes_since_ack -= packet::MTU * 2;
                self.flush_acks(sock, from).await?;
            }
            if !self.recent.note(packet.sequence) {
                return Ok(false);
            }
        }
        if packet.id == CompleteAgentMovement::ID {
            // LLClientView invokes CompleteMovement only for this circuit.
            // A root suppresses a second arrival. A child uses that packet to
            // become root, including on the circuit the source hop parked.
            if let Ok(movement) = packet.decode::<CompleteAgentMovement>()
                && movement.agent_data.circuit_code == expect.circuit_code
            {
                // The pin's event fires for every matching packet, before the
                // root-or-child dispatch below and with no dedup
                // (`LLClientView.cs` 9456–9463), so the region's arrival
                // listener sees a view child's packet and a second root packet
                // exactly as it sees the first root's. A full or closed channel
                // drops the event and the UDP loop moves on: a dropped firing
                // costs nothing, because the region's wiring holds its fetch
                // back while the forward delivers nothing
                // (`ferroan-region`'s `hg_arrival.rs`), so no firing consumes
                // the stored set, and once the fetch runs again the rows a
                // dropped firing would have answered stay for a later arrival
                // (`OfflineIMService.cs` 104–105, 116–117), and the first
                // firing cannot be dropped because the channel starts empty.
                // Only a full channel is the bound the
                // `docs/limits/region.movement-listener.md` entry names, and
                // only its drop carries the `region.movement-listener`
                // readout: the channel's configured depth as the bound and one
                // past it as the value, because `Sender::capacity` is the
                // remaining capacity and reads 0 at the instant the full send
                // failed. A closed channel's listener is gone rather than
                // full, its drop is not a bound hit, and nothing is reported.
                if let Some(listener) = self.arrival.movement.as_ref()
                    && let Err(mpsc::error::TrySendError::Full(_)) =
                        listener.try_send(MovementComplete)
                {
                    let configured = listener.max_capacity() as u64;
                    ferroan_diag::drop_bound(
                        REGION_MOVEMENT_LISTENER,
                        Kind::Hard,
                        configured,
                        configured + 1,
                        "movement",
                    );
                }
                let view = self.return_slot.as_ref().is_some_and(|slot| slot.is_view());
                let child = self
                    .return_slot
                    .as_ref()
                    .is_some_and(|slot| slot.is_child());
                if view {
                    // A Default-flag child stays a child. No AgentMovementComplete
                    // and no root report. CompleteMovement returns before MakeRootAgent
                    // when the view child never receives AgentData.
                    self.arrived = true;
                } else if child && !self.return_started {
                    let parked = self.arrived;
                    self.return_started = true;
                    self.arrived = true;
                    if parked {
                        // The viewer does not send UseCircuitCode again. It
                        // still requires a fresh handshake for this arrival.
                        let handshake = self
                            .handshake
                            .build(self.handshake.estate_owner == expect.agent_id, false);
                        self.send_message(sock, from, &handshake, true).await?;
                    }
                    self.return_wait = true;
                } else if !self.arrived {
                    // MakeRootAgent marks the child->root transition and triggers
                    // its detectors before CompleteMovement sends the arrival.
                    // Reserve the transition before starting service reporting so
                    // duplicates cannot produce a second notification or packet.
                    self.arrived = true;
                    if let Some(notify) = self.root_arrival.take() {
                        let (completed, completion) = oneshot::channel();
                        let _ = notify.send(RootArrival {
                            completed,
                            position: self.arrival.position,
                        });
                        self.arrival_completion = Some(completion);
                    } else {
                        self.send_arrival(sock, from, expect).await?;
                    }
                }
            }
        } else if packet.id == AgentPause::ID {
            self.paused = true;
        } else if packet.id == AgentResume::ID {
            self.paused = false;
            self.send_ping(sock, from).await?;
        } else if packet.id == CompletePingCheck::ID {
            if packet.decode::<CompletePingCheck>().is_ok()
                && let Some(sent) = self.last_ping
            {
                // Pinned C# uses the most recent ping timestamp without matching
                // PingID, ACK RTT samples, Karn filtering or exponential backoff.
                let elapsed_ms = Instant::now().duration_since(sent).as_secs_f64() * 1000.0;
                self.ping_ms = (0.8 * f64::from(self.ping_ms) + 0.2 * elapsed_ms) as u32;
                let sample = Duration::from_millis(u64::from(self.ping_ms) * 5);
                self.rto = if sample > self.timing.max_rto {
                    self.timing.max_rto
                } else {
                    sample.max(Duration::from_millis(250))
                };
            }
        } else if packet.id == StartPingCheck::ID {
            if let Ok(ping) = packet.decode::<StartPingCheck>() {
                let mut reply = CompletePingCheck::default();
                reply.ping_id.ping_id = ping.ping_id.ping_id;
                self.send_message(sock, from, &reply, false).await?;
            }
        } else if packet.id == ChatFromViewer::ID {
            // A script hears an avatar's words on every channel and the avatars
            // hear them on channel 0 and `DEBUG_CHANNEL` alone, which is the
            // pin's own order and not two gates: `ChatModule.OnChatFromClient`
            // raises the script engine's event at 164 and returns on another
            // channel at 167 before it serves the avatars at 185
            // (`ChatModule.cs` at Pin10). So the frame runs the region's
            // registrations over the line whatever the channel, and the fan-out
            // keeps the gate of its own.
            if let Some(seat) = &self.chat
                && let Ok(incoming) = packet.decode::<ChatFromViewer>()
            {
                let text = ferroan_protocol::field_str(&incoming.chat_data.message);
                let audience = seat.hub.audience();
                let speaker = expect.agent_id;
                // The seat holds the arrival's first and last name, which is the
                // name the pin's `DeliverSceneChat` reads off the sender when
                // the message carries none (`PhloxEngine.cs` 1057-1072 at
                // Pin10). A circuit with no seat in its own audience cannot reach
                // here: the arm holds one, and an empty name matches only the
                // wildcard registrations.
                let name = audience.name(speaker).unwrap_or_default();
                let places = self
                    .viewer_chat(
                        ferroan_scene::chat::ViewerChat {
                            speaker,
                            name: name.to_owned(),
                            kind: incoming.chat_data.type_,
                            channel: incoming.chat_data.channel,
                            message: text.to_owned(),
                        },
                        audience.seated_ids(),
                    )
                    .await;
                audience.publish(
                    speaker,
                    incoming.chat_data.type_,
                    incoming.chat_data.channel,
                    &text,
                    &places,
                );
            }
        } else if packet.id == ScriptDialogReply::ID {
            // `HandlerScriptDialogReply` (Q368, `LLClientView.cs` 9107–9124)
            // types a script dialog reply as one client chat line and hands it
            // to `OnChatFromClient`, reading the channel and the label off the
            // packet's `Data` block and nothing else. It is the arm above then
            // with one different byte, `ChatTypeEnum.Region` (39) in place of
            // the packet's own type, and it rides the same call: the frame runs
            // the region's registrations over the line on every channel —
            // `ChatModule.OnChatFromClient` raises the trigger at 164 *before*
            // the gate at 167, so a reply on a private channel still reaches
            // the entry — and answers with the poses the fan-out behind that
            // gate needs, which `publish` refuses off channel 0.
            // `NeedValidateIDs` already dropped a packet whose agent or session
            // mismatched the circuit, as 191's `AgentData` carries both ids.
            if let Some(seat) = &self.chat
                && let Ok(reply) = packet.decode::<ScriptDialogReply>()
            {
                let text = ferroan_protocol::field_str(&reply.data.button_label);
                let audience = seat.hub.audience();
                let speaker = expect.agent_id;
                // The seat holds the arrival's first and last name, which is
                // the name `DeliverSceneChat` reads off `chat.Sender` when the
                // handler leaves the line's `From` empty (`PhloxEngine.cs`
                // 1057-1072 at Pin10). An empty name matches only the wildcard
                // registrations.
                let name = audience.name(speaker).unwrap_or_default();
                let places = self
                    .viewer_chat(
                        ferroan_scene::chat::ViewerChat {
                            speaker,
                            name: name.to_owned(),
                            kind: REGION_CHAT_TYPE,
                            channel: reply.data.chat_channel,
                            message: text.to_owned(),
                        },
                        audience.seated_ids(),
                    )
                    .await;
                audience.publish(
                    speaker,
                    REGION_CHAT_TYPE,
                    reply.data.chat_channel,
                    &text,
                    &places,
                );
            }
        } else if packet.id == TeleportLandmarkRequest::ID {
            // HandleTeleportLandmarkRequest (LLClientView.cs 10709-10755): a
            // zero `Info.LandmarkID` is the home request and invokes
            // `OnTeleportHomeRequest` (10750) and nothing else; a non-zero one
            // reads the landmark asset, then invokes `OnTeleportLandmarkRequest`
            // (10754). Both legs are grid reads the pin runs on the viewer's own
            // packet thread, so both leave this loop and their answers come back
            // on the agent's seat (Q916).
            //
            // The arm compares neither embedded id, as the one above does not:
            // `TeleportLandmarkRequestPacket` leaves `NeedValidateIDs` false
            // (the template's `Info` block is not an `AgentData` block, and
            // `ferroan_protocol::id_check` answers `None` for 65, which is what
            // `valid_packet_ids` above consulted), so `LLUDPServer.cs`
            // 1327-1331 does not validate it either and this arm must not.
            if let Ok(request) = packet.decode::<TeleportLandmarkRequest>() {
                self.teleport_landmark_request(sock, from, expect, request.info.landmark_id)
                    .await?;
            }
        } else if packet.id == TeleportLocationRequest::ID {
            if let Ok(request) = packet.decode::<TeleportLocationRequest>() {
                self.local_teleport(sock, from, expect, &request).await?;
            }
        } else if packet.id == TeleportLureRequest::ID {
            // HandleTeleportLureRequest (LLClientView.cs 12280-12287) reads the
            // two ids and the LureID off the `Info` block, raises
            // OnTeleportLureRequest with the lure id and the teleport flags,
            // and returns. It compares neither id, and the pin's one general
            // comparison is conditional: `LLUDPServer.cs` 1327-1331 validates a
            // packet only `if (packet.NeedValidateIDs)`, and
            // `TeleportLureRequestPacket`'s constructor leaves that false
            // (OpenMetaverse `_Packets_.cs` 10682, confirmed against the 1.2.9
            // assembly the pin references). So the packet is not one the pin
            // identity-checks, and this arm must not either: who the client is,
            // the circuit's own endpoint and session already say, and the post
            // names `expect.agent_id` whatever the packet's `Info` block holds.
            // A wrong embedded id therefore still posts, for the circuit's own
            // agent, which is the pin's outcome and not a gap here.
            //
            // `LureModule.OnTeleportLureRequest` (192-201) then parses the lure
            // id and calls `Scene.RequestTeleportLocation`; both halves are the
            // frame's, so the post carries the lure id and the flags and no
            // more. The packet has no variable-length field, so `udp.datagram`
            // is the only bound and no limit id of its own is needed.
            if let Ok(request) = packet.decode::<TeleportLureRequest>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::TeleportLureRequest {
                        lure_id: request.info.lure_id,
                        flags: request.info.teleport_flags,
                    },
                );
            }
        } else if packet.id == ParcelPropertiesUpdate::ID {
            // HandleParcelPropertiesUpdate drops a session or agent mismatch
            // (LLClientView.cs 10905-10907); NeedValidateIDs already did, and
            // the arm checks again as the pin does. The four `Variable`
            // strings are bounded before the frame copies them
            // (`parcel.update-text`, docs/LIMITS.md).
            if let Ok(request) = packet.decode::<ParcelPropertiesUpdate>()
                && same_agent(
                    request.agent_data.agent_id,
                    request.agent_data.session_id,
                    expect,
                )
                && update_text_within_bounds(&request.parcel_data.name, "Name")
                && update_text_within_bounds(&request.parcel_data.desc, "Desc")
                && update_text_within_bounds(&request.parcel_data.music_url, "MusicURL")
                && update_text_within_bounds(&request.parcel_data.media_url, "MediaURL")
            {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ParcelPropertiesUpdate {
                        local_id: request.parcel_data.local_id,
                        args: parcel_update_args(&request.parcel_data),
                    },
                );
            }
        } else if packet.id == ParcelDivide::ID {
            // HandleParcelDivide (LLClientView.cs 10883-10890) casts each bound
            // with `(int)MathF.Round(...)`, midpoint to even and saturating,
            // and reads no AgentData id of its own: `NeedValidateIDs` already
            // dropped a packet whose agent or session mismatched the circuit.
            // The packet is `Unencoded` in the template, so `decode` reads its
            // body as it arrived.
            if let Ok(request) = packet.decode::<ParcelDivide>() {
                let data = &request.parcel_data;
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ParcelDivide {
                        west: divide_bound(data.west),
                        south: divide_bound(data.south),
                        east: divide_bound(data.east),
                        north: divide_bound(data.north),
                    },
                );
            }
        } else if packet.id == ParcelJoin::ID {
            // HandleParcelJoin (LLClientView.cs 10892-10899) casts each bound
            // with `(int)MathF.Round(...)`, midpoint to even and saturating —
            // all four of them, where the divide's East rides `Math.Round`
            // over a double — and reads no AgentData id of its own:
            // `NeedValidateIDs` already dropped a packet whose agent or
            // session mismatched the circuit. The packet is `Unencoded` in
            // the template, so `decode` reads its body as it arrived.
            if let Ok(request) = packet.decode::<ParcelJoin>() {
                let data = &request.parcel_data;
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ParcelJoin {
                        west: divide_bound(data.west),
                        south: divide_bound(data.south),
                        east: divide_bound(data.east),
                        north: divide_bound(data.north),
                    },
                );
            }
        } else if packet.id == ParcelBuy::ID {
            // HandleParcelBuyRequest (LLClientView.cs 8958-8966) reads the
            // Data and ParcelData blocks and passes the circuit's own agent
            // id; the general id check already covered the packet's
            // AgentData, and the handler hardcodes `authenticated` false
            // (8965). The blocks carry no text, so the S32 price and area
            // are the only values, and i32 bounds them.
            if let Ok(request) = packet.decode::<ParcelBuy>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ParcelBuy(ferroan_scene::parcels::buy::LandBuyArgs {
                        agent_id: expect.agent_id,
                        group_id: request.data.group_id,
                        final_: request.data.final_,
                        group_owned: request.data.is_group_owned,
                        remove_contribution: request.data.remove_contribution,
                        parcel_local_id: request.data.local_id,
                        parcel_area: request.parcel_data.area,
                        parcel_price: request.parcel_data.price,
                        ..Default::default()
                    }),
                );
            }
        } else if packet.id == ParcelSetOtherCleanTime::ID {
            // HandleParcelSetOtherCleanTime reads no AgentData id;
            // NeedValidateIDs already did.
            if let Ok(request) = packet.decode::<ParcelSetOtherCleanTime>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ParcelSetOtherCleanTime {
                        local_id: request.parcel_data.local_id,
                        seconds: request.parcel_data.other_clean_time,
                    },
                );
            }
        } else if packet.id == ParcelDwellRequest::ID {
            // `HandleParcelDwellRequest` (LLClientView.cs 11006-11009) reads
            // only `Data.LocalID`; the packet's `ParcelID` is "filled in on
            // sim" and ignored. The handler-table flag is the template's
            // NeedValidateIDs ids, which `valid_packet_ids` above already
            // ran; the pin's handler adds no second check, so this arm adds
            // none either.
            if let Ok(request) = packet.decode::<ParcelDwellRequest>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ParcelDwellRequest {
                        local_id: request.data.local_id,
                    },
                );
            }
        } else if packet.id == ParcelInfoRequest::ID {
            // HandleParcelInfoRequest reads only `Data.ParcelID`
            // (`LLClientView.cs` 10828-10836); NeedValidateIDs already
            // covered the agent and the session. The handler's answer is the
            // `ParcelInfoReply` on the agent's feed, not a return here.
            if let Ok(request) = packet.decode::<ParcelInfoRequest>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ParcelInfoRequest(request.data.parcel_id),
                );
            }
        } else if packet.id == ParcelReturnObjects::ID {
            // HandleParcelReturnObjects (LLClientView.cs 10975-10990) reads
            // the packet's own ids and checks no AgentData id; the general
            // NeedValidateIDs check already dropped a mismatched packet, as
            // the pin's ValidIDs does. The two Variable lists ride the
            // format's u8 counts, so each post copies at most 255 ids.
            if let Ok(request) = packet.decode::<ParcelReturnObjects>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ParcelReturnObjects {
                        local_id: request.parcel_data.local_id,
                        return_type: request.parcel_data.return_type,
                        owner_ids: request
                            .owner_i_ds
                            .iter()
                            .map(|block| block.owner_id)
                            .collect(),
                        task_ids: request
                            .task_i_ds
                            .iter()
                            .map(|block| block.task_id)
                            .collect(),
                    },
                );
            }
        } else if packet.id == ParcelRelease::ID {
            // HandleParcelRelease reads only `Data.LocalID`
            // (LLClientView.cs 10963-10967); NeedValidateIDs already covered
            // the agent and the session, so the arm checks no id itself.
            if let Ok(request) = packet.decode::<ParcelRelease>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ParcelRelease {
                        local_id: request.data.local_id,
                    },
                );
            }
        } else if packet.id == ParcelReclaim::ID {
            // HandleParcelReclaim reads only `Data.LocalID`
            // (LLClientView.cs 10969-10973); NeedValidateIDs already covered
            // the agent and the session.
            if let Ok(request) = packet.decode::<ParcelReclaim>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ParcelReclaim {
                        local_id: request.data.local_id,
                    },
                );
            }
        } else if packet.id == ParcelDeedToGroup::ID {
            // HandleParcelDeedToGroup (LLClientView.cs 12126-12133) returns
            // before decoding while `m_GroupsModule is null` (12128-12129):
            // with no groups module registered the packet is dropped and
            // nothing posts. The region installs the flag from
            // `GroupsClient::registered`; a circuit the region has not armed
            // drops it too, as the shipped unregistered module does.
            if self.groups_module
                && let Ok(request) = packet.decode::<ParcelDeedToGroup>()
            {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ParcelDeedToGroup {
                        local_id: request.data.local_id,
                        group_id: request.data.group_id,
                    },
                );
            }
        } else if packet.id == ModifyLand::ID {
            // HandleModifyLand (`LLClientView.cs` 9283-9307): an empty
            // `ParcelData` list returns, and otherwise the pin fires
            // `OnModifyTerrain` once per block with the block's brush size —
            // the extended list's when it reaches that block, else the old
            // viewer's fallback `1 << min((int)BrushSize, 2)` (LLToolBrushLand
            // sends 0, 1, 2 for 1, 2 and 4 m). The general `NeedValidateIDs`
            // check already dropped a mismatched packet, as the pin's
            // ValidIDs does. Both Variable lists ride the format's u8 counts,
            // so a post copies at most 255 blocks.
            if let Ok(request) = packet.decode::<ModifyLand>()
                && !request.parcel_data.is_empty()
            {
                let blocks = request
                    .parcel_data
                    .iter()
                    .enumerate()
                    .map(|(index, block)| {
                        let brush_size = request.modify_block_extended.get(index).map_or(
                            f32::from(1u8 << request.modify_block.brush_size.min(2)),
                            |extended| extended.brush_size,
                        );
                        ferroan_scene::BrushInput {
                            action: request.modify_block.action,
                            height: request.modify_block.height,
                            strength: request.modify_block.seconds,
                            brush_size,
                            north: block.north,
                            west: block.west,
                            south: block.south,
                            east: block.east,
                            // The tenth argument (LLClientView.cs 9305, the
                            // delegate's last parameter at `IClientAPI.cs`
                            // 61-62): the block's own `LocalID`, which is
                            // `parcelLocalID` at TerrainModule.cs 1365. It
                            // chooses between the flood's two arms — `-1` at
                            // 1471 and any other id at 1485 — and is unread on
                            // the point branch's road (1380-1432), which the
                            // corners decide.
                            parcel_local_id: block.local_id,
                        }
                    })
                    .collect();
                self.post_scene(expect.agent_id, SceneCall::ModifyTerrain(blocks));
            }
        } else if packet.id == ParcelSelectObjects::ID {
            // HandleParcelSelectObjects (LLClientView.cs 10935-10949) reads the
            // parcel's local id, the return type and the owner list, and passes
            // the circuit's own client as the requester; NeedValidateIDs already
            // dropped an agent or session mismatch. The return type is the
            // packet's u32, which the pin widens with Convert.ToInt32 (10948); a
            // value past i32::MAX throws there and selects nothing, and every
            // type the frame compares is small, so the u32 is carried as read.
            if let Ok(request) = packet.decode::<ParcelSelectObjects>() {
                let return_ids = request
                    .return_i_ds
                    .iter()
                    .map(|block| block.return_id)
                    .collect();
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ParcelSelectObjects {
                        local_id: request.parcel_data.local_id,
                        request_type: request.parcel_data.return_type,
                        return_ids,
                    },
                );
            }
        } else if packet.id == ParcelGodForceOwner::ID {
            // HandleParcelGodForceOwner (LLClientView.cs 10957-10961) reads
            // `Data.LocalID` and `Data.OwnerID` and passes the client itself;
            // the module's gate is `Permissions.IsGod(remote_client.AgentId)`
            // (1731), so the arm checks the packet's own ids the way
            // HandleParcelPropertiesUpdate does. Neither field is text, so the
            // `parcel.update-text` bound does not apply.
            if let Ok(request) = packet.decode::<ParcelGodForceOwner>()
                && same_agent(
                    request.agent_data.agent_id,
                    request.agent_data.session_id,
                    expect,
                )
            {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ParcelGodForceOwner {
                        local_id: request.data.local_id,
                        owner: request.data.owner_id,
                    },
                );
            }
        } else if packet.id == ParcelGodMarkAsContent::ID {
            // HandleParcelGodMarkAsContent (LLClientView.cs 8911-8920) reads no
            // id of its own: it invokes the handler with `c.m_agentId` and the
            // packet's `ParcelData.LocalID`. NeedValidateIDs already dropped a
            // packet whose agent or session mismatched the circuit.
            if let Ok(request) = packet.decode::<ParcelGodMarkAsContent>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ParcelGodMark {
                        local_id: request.parcel_data.local_id,
                    },
                );
            }
        } else if packet.id == ParcelObjectOwnersRequest::ID {
            // `HandleParcelObjectOwnersRequest` (LLClientView.cs 10951-10955)
            // reads only `ParcelData.LocalID` and passes the client itself, so
            // the general id check above is the whole of the session gate — as
            // the pin's own table entry marks this handler `doasync` (8630),
            // the post below is the queue.
            if let Ok(request) = packet.decode::<ParcelObjectOwnersRequest>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ParcelObjectOwners {
                        local_id: request.parcel_data.local_id,
                    },
                );
            }
        } else if packet.id == FreezeUser::ID {
            // HandleFreezeUser (LLClientView.cs 8922-8932) reads no id of its
            // own: it invokes the handler with `c.m_agentId`, `Data.Flags` and
            // `Data.TargetID`. NeedValidateIDs already dropped a packet whose
            // agent or session mismatched the circuit. The pin returns early
            // when no module subscribed to the event (8924-8925); the frame is
            // the handler here, so there is no such leg.
            if let Ok(request) = packet.decode::<FreezeUser>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ParcelFreeze {
                        flags: request.data.flags,
                        target: request.data.target_id,
                    },
                );
            }
        } else if packet.id == EjectUser::ID {
            // HandleEjectUser (8934-8944) is the same three reads, and the same
            // null-delegate leg (8936-8937) with no counterpart here.
            if let Ok(request) = packet.decode::<EjectUser>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ParcelEject {
                        flags: request.data.flags,
                        target: request.data.target_id,
                    },
                );
            }
        } else if packet.id == ParcelPropertiesRequest::ID {
            if let Ok(request) = packet.decode::<ParcelPropertiesRequest>() {
                self.forward_parcel_request(expect, &request).await?;
            }
        } else if packet.id == ParcelAccessListRequest::ID {
            // HandleParcelAccessListRequest (LLClientView.cs 10838-10844)
            // passes the packet's ids to the module, whose SendAccessList
            // reads none of them; the general check already covered the two.
            if let Ok(request) = packet.decode::<ParcelAccessListRequest>() {
                self.forward_access_request(expect, &request).await?;
            }
        } else if packet.id == ParcelAccessListUpdate::ID {
            // HandleParcelAccessListUpdate (10846-10872) builds each entry
            // from the block's ID, Time and Flags and passes the packet's
            // AgentData, Flags, TransactionID and LocalID to the module. The
            // block's own flags never reach a stored entry (LandObject.cs
            // 1157-1162), so only the ID and the Time travel. The arm checks
            // the ids again, as the pin's handler passes them on, and the
            // general check runs first.
            if let Ok(request) = packet.decode::<ParcelAccessListUpdate>()
                && same_agent(
                    request.agent_data.agent_id,
                    request.agent_data.session_id,
                    expect,
                )
            {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ParcelAccessUpdate {
                        flags: request.data.flags,
                        transaction_id: request.data.transaction_id,
                        local_id: request.data.local_id,
                        entries: request
                            .list
                            .iter()
                            .map(|block| (block.id, block.time))
                            .collect(),
                    },
                );
            }
        } else if packet.id == ParcelBuyPass::ID {
            // HandleParcelBuyPass (LLClientView.cs 8946-8956) invokes the
            // scene with the circuit's own agent id and the packet's
            // ParcelData.LocalID; the packet's AgentData ids are the
            // template's NeedValidateIDs pair, which `valid_packet_ids`
            // above already ran, and the handler adds no second check.
            if let Ok(request) = packet.decode::<ParcelBuyPass>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ParcelBuyPass {
                        local_id: request.parcel_data.local_id,
                    },
                );
            }
        } else if packet.id == SetStartLocationRequest::ID {
            // HandleSetStartLocationRequest (LLClientView.cs 9570-9594) reads
            // the packet's StartLocationData and invokes the event with the
            // circuit's own client. The pin's 255.5 sentinel substitution at
            // 9577-9590 runs at the frame, which holds the frozen pose, so the
            // pair is posted raw; `LocationID` reaches ClientOnSetHome as
            // `flags` (LandManagementModule.cs 2646), which its body never
            // reads. The packet's AgentData ids are the template's id-check
            // pair, which `valid_packet_ids` above already ran.
            if let Ok(request) = packet.decode::<SetStartLocationRequest>() {
                let position = request.start_location_data.location_pos;
                let look_at = request.start_location_data.location_look_at;
                self.post_scene(
                    expect.agent_id,
                    SceneCall::SetHome {
                        position: [position.x, position.y, position.z],
                        look_at: [look_at.x, look_at.y, look_at.z],
                    },
                );
            }
        } else if packet.id == RegionHandshakeReply::ID {
            if let Ok(reply) = packet.decode::<RegionHandshakeReply>() {
                self.forward_handshake_reply(expect, reply.region_info.flags);
            }
        } else if packet.id == RegionHandleRequest::ID {
            // HandleRegionHandleRequest (LLClientView.cs 10822-10826) raises
            // `OnRegionHandleRequest` with `RequestBlock.RegionID` and nothing
            // else. The tree's one subscriber is
            // `ServiceThrottleModule.OnRegionHandleRequest`
            // (`ServiceThrottleModule.cs` 107-134 at Pin10
            // `7dbaf74dd6`), which queues the row read on its processor engine
            // and sends `SendRegionHandle` only for a live client, a row that
            // answered and a handle that is not zero; every other answer is
            // silence (Q916).
            //
            // The arm reads no id at all: the packet carries one block with one
            // field, `ferroan_protocol::id_check` answers `None` for 309 and
            // `valid_packet_ids` above therefore let it through unvalidated, as
            // the pin's `LLUDPServer.cs` 1327-1331 does.
            if let Ok(request) = packet.decode::<RegionHandleRequest>() {
                self.region_handle_request(request.request_block.region_id)
                    .await?;
            }
        } else if packet.id == RequestMultipleObjects::ID {
            if let Ok(request) = packet.decode::<RequestMultipleObjects>() {
                self.forward_object_request(expect, &request).await?;
            }
        } else if packet.id == MapBlockRequest::ID {
            if let Ok(request) = packet.decode::<MapBlockRequest>() {
                self.request_map_blocks(&request);
            }
        } else if packet.id == MapNameRequest::ID {
            if let Ok(request) = packet.decode::<MapNameRequest>() {
                self.request_map_name(&request);
            }
        } else if packet.id == UUIDNameRequest::ID {
            self.request_names(packet)?;
        } else if packet.id == AvatarPickerRequest::ID {
            // Q920: the (26) people search, beside the (237) name lookup above
            // because `UserManagementModule.EventManager_OnNewClient` subscribes
            // to both on the same client (`UserManagementModule.cs` 190-195 at
            // Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a` — the avatar
            // picker at 194) and the packet is registered async on the pin's one
            // engine (`LLClientView.cs` 8567).
            if let Ok(request) = packet.decode::<AvatarPickerRequest>() {
                self.request_avatar_picker(expect, &request)?;
            }
        } else if packet.id == AgentThrottle::ID {
            if let Ok(throttle) = packet.decode::<AgentThrottle>() {
                self.throttle
                    .set_throttles(&throttle.throttle.throttles, 1.0);
            }
        } else if packet.id == AgentUpdate::ID {
            if let Ok(update) = packet.decode::<AgentUpdate>() {
                self.forward_agent_update(expect, packet.sequence, &update);
            }
        } else if packet.id == AgentAnimation::ID {
            if let Ok(animation) = packet.decode::<AgentAnimation>() {
                self.forward_agent_animation(expect, &animation);
            }
        } else if packet.id == ViewerEffect::ID {
            // `HandleViewerEffect` (`LLClientView.cs` 9026-9048) reads the
            // blocks and nothing else: the sender is the client's own
            // authenticated agent, which the general id check already matched
            // against the packet's `AgentData`, and `Scene.ProcessViewerEffect`
            // is the walk the event reaches (`Scene.PacketHandlers.cs`
            // 493-529, subscribed at `Scene.cs` 3720).
            if let Ok(effect) = packet.decode::<ViewerEffect>() {
                self.post_scene(expect.agent_id, SceneCall::ViewerEffect(effect.effect));
            }
        } else if packet.id == SetAlwaysRun::ID {
            if let Ok(update) = packet.decode::<SetAlwaysRun>() {
                self.forward_always_run(expect, update.agent_data.always_run);
            }
        } else if packet.id == AgentRequestSit::ID {
            // `LLClientView.HandleAgentRequestSit` (9477-9491) reads the target
            // and the offset; the agent id is the circuit's own.
            if let Ok(request) = packet.decode::<AgentRequestSit>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::SitRequest {
                        target: request.target_object.target_id,
                        offset: request.target_object.offset.to_array(),
                    },
                );
            }
        } else if packet.id == AgentSit::ID {
            // `LLClientView.HandleAgentSit` (9493-9506) reads only the agent id,
            // which the authenticated context already holds, so the unencoded
            // body needs no decode.
            self.post_scene(expect.agent_id, SceneCall::AgentSit);
        } else if packet.id == ScriptAnswerYes::ID {
            // `LLClientView.HandleScriptAnswerYes` (10121-10125 at Pin10)
            // reads the three `Data` fields and nothing else: the packet's
            // `AgentData` is the viewer's own claim and the pin never reads
            // it, so the answering agent is the circuit's authenticated one
            // and `LSLSystemAPI.cs` 3317 writes that one onto the item. The
            // packet is `NotTrusted` and carries `AgentID` at body offset 0
            // and `SessionID` at 16, so `valid_packet_ids` has already held
            // both against this circuit before the chain runs and a claim
            // naming another agent never reaches the frame.
            if let Ok(answer) = packet.decode::<ScriptAnswerYes>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ScriptAnswer {
                        task_id: answer.data.task_id,
                        item_id: answer.data.item_id,
                        questions: answer.data.questions,
                    },
                );
            }
        } else if packet.id == GetScriptRunning::ID {
            // `LLClientView.HandleGetScriptRunning` (11481-11485 at Pin10)
            // reads the two `Script` fields and nothing else. The packet
            // carries no `AgentData`, so `valid_packet_ids` has no offsets for
            // it and the gate passes; the actor is still the circuit's
            // authenticated agent, which is what
            // `Scene.GetScriptRunning` (`Scene.Inventory.cs` 3576-3579) takes
            // off the client view the handler hands over.
            if let Ok(request) = packet.decode::<GetScriptRunning>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::GetScriptRunning {
                        object_id: request.script.object_id,
                        item_id: request.script.item_id,
                    },
                );
            }
        } else if packet.id == SetScriptRunning::ID {
            // `LLClientView.HandleSetScriptRunning` (11487-11491) reads the
            // three `Script` fields and not the packet's `AgentData`: the pin
            // hands the client view to the event and
            // `Scene.SetScriptRunning` (`Scene.Inventory.cs` 3561-3574) takes
            // `controllingClient.AgentId`, so the acting agent is the
            // circuit's authenticated one. The packet is `NotTrusted` and
            // carries `AgentID` at body offset 0 and `SessionID` at 16, so
            // `valid_packet_ids` has already held both against this circuit
            // before the chain runs.
            if let Ok(request) = packet.decode::<SetScriptRunning>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::SetScriptRunning {
                        object_id: request.script.object_id,
                        item_id: request.script.item_id,
                        running: request.script.running,
                    },
                );
            }
        } else if packet.id == ScriptReset::ID {
            // `LLClientView.HandleScriptReset` (11493-11497) reads the two
            // `Script` fields and not the packet's `AgentData`, for the reason
            // above; `Scene.PacketHandlers.ProcessScriptReset` (480-491) then
            // resolves the part, runs `CanResetScript` against the client
            // view's agent and triggers the reset.
            if let Ok(request) = packet.decode::<ScriptReset>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ScriptReset {
                        object_id: request.script.object_id,
                        item_id: request.script.item_id,
                    },
                );
            }
        } else if packet.id == RequestObjectPropertiesFamily::ID {
            if let Ok(request) = packet.decode::<RequestObjectPropertiesFamily>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::PropertiesFamily {
                        object_id: request.object_data.object_id,
                        request_flags: request.object_data.request_flags,
                    },
                );
            }
        } else if packet.id == ObjectSelect::ID {
            if let Ok(request) = packet.decode::<ObjectSelect>() {
                let ids = request
                    .object_data
                    .iter()
                    .map(|block| block.object_local_id)
                    .collect();
                self.post_scene(expect.agent_id, SceneCall::ObjectSelect(ids));
            }
        } else if packet.id == DeRezObject::ID {
            if let Ok(request) = packet.decode::<DeRezObject>() {
                // The other destinations (SaveToExisting 0, GodTakeCopy 5 and
                // Return 9) have no Ferroan path yet and stay unhandled.
                let action = request.agent_block.destination;
                if action == DEREZ_DELETE || action == DEREZ_TAKE || action == DEREZ_TAKE_COPY {
                    let ids = request
                        .object_data
                        .iter()
                        .map(|block| block.object_local_id)
                        .collect();
                    // The completing packet carries the action and the folder,
                    // as `HandlerDeRezObject` invokes with its own fields.
                    if let Some(ids) = collect_derez(
                        &mut self.derez,
                        request.agent_block.transaction_id,
                        request.agent_block.packet_count,
                        request.agent_block.packet_number,
                        ids,
                    ) {
                        let call = if action == DEREZ_DELETE {
                            SceneCall::DeRezDelete {
                                destination_id: request.agent_block.destination_id,
                                local_ids: ids,
                            }
                        } else {
                            SceneCall::DeRezTake {
                                take_copy: action == DEREZ_TAKE_COPY,
                                destination_id: request.agent_block.destination_id,
                                local_ids: ids,
                            }
                        };
                        self.post_scene(expect.agent_id, call);
                    }
                }
            }
        } else if packet.id == ObjectAdd::ID {
            if let Ok(request) = packet.decode::<ObjectAdd>()
                && same_agent(
                    request.agent_data.agent_id,
                    request.agent_data.session_id,
                    expect,
                )
            {
                self.post_scene(expect.agent_id, SceneCall::ObjectAdd(rez_request(&request)));
            }
        } else if packet.id == RezObject::ID {
            // `HandlerRezObject` reads no AgentData id; NeedValidateIDs already
            // did. A non-zero `FromTaskID` rezzes from a prim's inventory,
            // which has no Ferroan path yet and stays unhandled.
            if let Ok(request) = packet.decode::<RezObject>()
                && request.rez_data.from_task_id.is_nil()
            {
                let rez = &request.rez_data;
                self.post_scene(
                    expect.agent_id,
                    SceneCall::RezObject(InventoryRez {
                        item_id: request.inventory_data.item_id,
                        group: request.agent_data.group_id,
                        ray_start: rez.ray_start.to_array(),
                        ray_end: rez.ray_end.to_array(),
                        ray_target: rez.ray_target_id,
                        ray_end_is_intersection: rez.ray_end_is_intersection,
                        rez_selected: rez.rez_selected,
                    }),
                );
            }
        } else if packet.id == ImprovedInstantMessage::ID {
            // `HandlerImprovedInstantMessage` (LLClientView.cs 9126-9149)
            // reads the message off the packet and hands it to whatever the
            // sender's client subscribed; `InventoryTransferModule.OnNewClient`
            // subscribes one (125-129). Both AgentData ids are this circuit's
            // own: `valid_packet_ids` above ran the template's `NeedValidateIDs`
            // check, which is what `LLClientView.ValidIDs` does, so the sender
            // is `expect.agent_id` and the packet's own agent id is the same
            // value. The offer (Q625), the module's three other arms
            // (Q665: accept 5, decline 6, task accept 10, task decline 11), a
            // group chat session's four (Q753) and the five private-message
            // dialogs (Q943) and a group notice (Q942) have a Ferroan path;
            // the remaining dialogs post nothing, as the pin's `switch` falls
            // through for them.
            if let Ok(request) = packet.decode::<ImprovedInstantMessage>() {
                let block = &request.message_block;
                let dialog = block.dialog;
                if dialog == ferroan_scene::inventory_transfer::DIALOG_INVENTORY_OFFERED {
                    self.post_scene(
                        expect.agent_id,
                        SceneCall::InventoryOffer(ferroan_scene::inventory_transfer::OfferPacket {
                            recipient: block.to_agent_id,
                            // `Util.FieldToString` for the name (9132): the
                            // last byte goes, then the cut at the first NUL, CR
                            // or LF, and a field with any byte outside printable
                            // ASCII, tab, CR, LF or NUL becomes a hex dump of
                            // the whole field (`Util.cs` 1680-1740). The
                            // recipient's packet carries what that returns,
                            // written back at 1206.
                            from_name: ferroan_protocol::field_to_string(&block.from_agent_name),
                            // `Utils.BytesToString` for the message, which
                            // keeps an embedded NUL and drops one trailing one.
                            message: message_str(&block.message),
                            position: block.position.to_array(),
                            from_group: block.from_group,
                            bucket: block.binary_bucket.clone(),
                        }),
                    );
                } else if dialog == ferroan_scene::inventory_transfer::DIALOG_INVENTORY_ACCEPTED
                    || dialog == ferroan_scene::inventory_transfer::DIALOG_INVENTORY_DECLINED
                    || dialog == ferroan_scene::inventory_transfer::DIALOG_TASK_INVENTORY_ACCEPTED
                    || dialog == ferroan_scene::inventory_transfer::DIALOG_TASK_INVENTORY_DECLINED
                {
                    // Q665: the acceptor answers an offer. `MessageBlock.ID` is
                    // the session id the offer's message set to the copy's id
                    // (243) and the viewer echoes back. The offline byte is
                    // read the way the pin's handler reads it —
                    // `MessageBlock.Offline != 0` at `LLClientView.cs` 9143,
                    // handed to the constructor's `bool` and written 1 or 0
                    // (`GridInstantMessage.cs` 88-91) — so a viewer byte above
                    // 1 forwards as 1 and the raw byte never reaches the wire,
                    // which writes `im.offline` unchanged at 1193. The offer's
                    // rewrite forces 0 regardless (256, 262).
                    self.post_scene(
                        expect.agent_id,
                        SceneCall::InventoryResponse(
                            ferroan_scene::inventory_transfer::ResponsePacket {
                                giver: block.to_agent_id,
                                dialog,
                                from_name: ferroan_protocol::field_to_string(
                                    &block.from_agent_name,
                                ),
                                message: message_str(&block.message),
                                position: block.position.to_array(),
                                from_group: block.from_group,
                                offline: u8::from(block.offline != 0),
                                session: block.id,
                                bucket: block.binary_bucket.clone(),
                            },
                        ),
                    );
                } else if crate::group_chat::is_session_dialog(dialog) {
                    // Q753: a group chat session's four dialogs. The pin builds
                    // its `GridInstantMessage` at `LLClientView.cs` 9135-9146
                    // and raises `OnInstantMessage` at 9148, so
                    // `im.fromAgentID` is the packet's own
                    // `AgentData.AgentID` (9136) — the id `valid_packet_ids`
                    // above already matched against this circuit, and not a
                    // field a sender could put in the block — while
                    // `im.toAgentID` is `MessageBlock.ToAgentID` (9138) and
                    // `im.imSessionID` is `MessageBlock.ID` (9142), the same
                    // session field the inventory acceptor reads at 3954.
                    //
                    // Q754 adds the six the fan-out carries to the recipient:
                    // the name (9132), the text (9133), `fromGroup` (9140),
                    // `Offline != 0` (9143), `Position` (9144) and the bucket
                    // (9145), each read off the same block by the same switch
                    // as the inventory response above. The three the pin's own
                    // scene constructor stamps — `ParentEstateID`, `RegionID`
                    // and the `addTimestamp` `timestamp` — are the region's to
                    // read, and are not here.
                    //
                    // All four are posted and the module decides. Its
                    // `OnInstantMessage` (649-725) acts on 15 and 17; 13 and 18
                    // are read only by `ProcessMessageFromGroupSession`
                    // (550-597), which at this pin is reached from the
                    // fan-out (P5.23g) and never from a viewer's own packet.
                    self.post_scene(
                        expect.agent_id,
                        SceneCall::GroupChat(crate::group_chat::Packet {
                            dialog,
                            from_agent: expect.agent_id,
                            to_agent: block.to_agent_id,
                            session: block.id,
                            from_agent_name: ferroan_protocol::field_to_string(
                                &block.from_agent_name,
                            ),
                            from_group: block.from_group,
                            message: message_str(&block.message),
                            offline: u8::from(block.offline != 0),
                            position: block.position.to_array(),
                            bucket: block.binary_bucket.clone(),
                        }),
                    );
                } else if dialog == crate::friends::DIALOG_FRIENDSHIP_OFFERED {
                    // Q914: `FriendsModule.OnInstantMessage` (667-696), which
                    // `OnNewClient` subscribes at 354 — the first of its six —
                    // and which acts on this one dialog and no other. The pin
                    // reaches it from the same `HandlerImprovedInstantMessage`
                    // (9126-9149) the three arms above are reached from, on the
                    // same async registration (8546), so the post rides this
                    // circuit's one engine.
                    //
                    // `MessageBlock.ID` and `FromAgentName` are not read, and
                    // the reason is `ForwardFriendshipOffer` (702-703), which
                    // overwrites both before anything reads them.
                    self.request_friendship_offer(expect, block)?;
                } else if crate::private_message::is_private_dialog(dialog) {
                    // Q943: a viewer's private message, the typing indicators and
                    // object mail — the five `InstantMessageModule.OnInstantMessage`
                    // (141-190) admits. The pin builds its `GridInstantMessage` at
                    // 9135-9146 and raises `OnInstantMessage` at 9148, and the two
                    // modules that subscribe are told apart by the dialog byte
                    // alone, so this arm and the three above it read the same block
                    // with the same four text reads.
                    //
                    // `from_agent` is `expect.agent_id` and not a field of the
                    // packet, for the reason the group chat arm above gives:
                    // `MessageBlock` carries no agent id, and `valid_packet_ids`
                    // has already matched `AgentData.AgentID` against this
                    // circuit, which is what makes 9136's `im.fromAgentID` the
                    // sender and not a claim. `from_agent_name` is the claimed
                    // name and the pin sends it unchanged: `OnViewerInstantMessage`,
                    // which would replace it with the client's own first and last
                    // name, is commented out at `InstantMessageModule.cs` 134-140.
                    // The region measures it rather than trusting it
                    // (`docs/found/Q943.md`).
                    self.post_scene(
                        expect.agent_id,
                        SceneCall::PrivateMessage(crate::private_message::Packet {
                            dialog,
                            from_agent: expect.agent_id,
                            to_agent: block.to_agent_id,
                            session: block.id,
                            from_agent_name: ferroan_protocol::field_to_string(
                                &block.from_agent_name,
                            ),
                            from_group: block.from_group,
                            message: message_str(&block.message),
                            offline: u8::from(block.offline != 0),
                            position: block.position.to_array(),
                            bucket: block.binary_bucket.clone(),
                        }),
                    );
                } else if dialog == crate::group_notice_send::DIALOG_GROUP_NOTICE {
                    // Q942: a group notice. The pin's `GroupsModule` reads this
                    // dialog's arm of `OnInstantMessage` (427-533), which the
                    // client raises `OnInstantMessage` for at `LLClientView.cs`
                    // 9148 with the same `GridInstantMessage` the two branches
                    // above build, so the five fields below are 9132-9145 read
                    // off the same block by the same switch. The dialog is not
                    // carried because one dialog has one post, and the notice id
                    // is not taken from `MessageBlock.ID`: 453 mints its own.
                    //
                    // The bucket rides whole and unbounded here. Its first byte
                    // and its length are 458's test, its decode is 467's, and
                    // every bound it meets is the decode's own
                    // (`ferroan_llsd`'s input budget and the region's bucket
                    // caps); capping it in the switch would put a second,
                    // different cut in front of the one the pin makes.
                    //
                    // Q942's FIX 1: the post rides this circuit's one group
                    // worker, the queue the (58) and (60) arms already ride,
                    // and not `post_scene`. The pin registers
                    // `ImprovedInstantMessage` async at 8546 on the client's
                    // one `m_asyncPacketProcess` (555, 786) — its concurrency
                    // is 1 (`JobEngine.cs` 71, 75) and one action runs to
                    // completion before the next is taken (246) — so a list
                    // request the viewer sends just after a notice always reads
                    // the group with that notice stored, and the worker is
                    // where that order lives here. The region answers the post
                    // only when the arm's work is done
                    // (`group_notice_post`'s marked parts answer). The answer
                    // is void: the pin's arm returns nothing and the viewer
                    // reads no packet for dialog 32.
                    self.request_group_notice_send(
                        expect,
                        crate::group_notice_send::Packet {
                            from_agent: expect.agent_id,
                            to_group: block.to_agent_id,
                            from_agent_name: ferroan_protocol::field_to_string(
                                &block.from_agent_name,
                            ),
                            message: message_str(&block.message),
                            bucket: block.binary_bucket.clone(),
                        },
                    )?;
                } else if dialog
                    == crate::group_notice_attachment::DIALOG_GROUP_NOTICE_INVENTORY_ACCEPTED
                    || dialog
                        == crate::group_notice_attachment::DIALOG_GROUP_NOTICE_INVENTORY_DECLINED
                {
                    // Q771: the viewer answering a notice it was sent. The pin reads
                    // these two dialogs in the `if` at 535 and the `else if` at 589
                    // of the one handler 342 is, inside the same
                    // `HandlerImprovedInstantMessage` (9126-9149) that raises
                    // `OnInstantMessage` for the create path above, so the four
                    // fields below are the same block read by the same switch and
                    // the post rides the same one group worker (Q942's FIX 1).
                    //
                    // The dialog is carried rather than split into two posts because
                    // the pin's two arms are one chain over one byte: 537 and 591
                    // each test `m_groupNoticesEnabled` and nothing else differs
                    // between the two entries, and [`SceneCall::GroupChat`] already
                    // carries four dialogs on one post for the same reason.
                    //
                    // `block.binary_bucket` is cut to the sixteen bytes 552-554 can
                    // decide from and not carried whole as the create path's is:
                    // that one rides into an LLSD decode whose own budget bounds it,
                    // and this one has no decode behind it. The byte order 554 reads
                    // is the region's to decode and the region's port to record.
                    self.request_group_notice_attachment(
                        expect,
                        crate::group_notice_attachment::Packet {
                            dialog,
                            from_agent: expect.agent_id,
                            notice: block.id,
                            bucket: crate::group_notice_attachment::first_sixteen(
                                &block.binary_bucket,
                            ),
                        },
                    )?;
                }
            }
        } else if packet.id == AcceptFriendship::ID {
            // `HandlerAcceptFriendship` (LLClientView.cs 9151-9167), registered
            // async at 8547: it reads `TransactionBlock.TransactionID` (9159),
            // collects `FolderData` into a list with no cap (9161-9164) and
            // raises `OnApproveFriendRequest`, which `FriendsModule` answers at
            // 734-738 with `AddFriendship`. `AgentData` carries both ids, so the
            // same-agent check above ran as it does for every message
            // `Packet.ValidIDs` covers.
            //
            // The list has no reader: `AddFriendship` passes only `client.AgentId`
            // and `friendID` on, and the calling card it makes (745) is
            // `ccm?.CreateCallingCard(agentID, friendID, UUID.Zero)` — the
            // folders are not an argument to it — and a Ferroan region registers
            // no `ICallingCardModule`, so the null-conditional call is a no-op.
            // The count is the wire format's: `FolderData` is a variable block
            // list whose count is one byte, so at most 255 fit one packet, and
            // none of them is read.
            //
            // The friend is the transaction field. The delegate that carries it
            // is declared `FriendActionDelegate(IClientAPI, UUID transactionID,
            // List<UUID>)` (`IClientAPI.cs` 304-305) and the module's own
            // parameter is named `friendID` (`FriendsModule.cs` 734); the value
            // stored is this one, and `docs/found/Q914.md` records the two names.
            if let Ok(request) = packet.decode::<AcceptFriendship>() {
                self.request_friendship_accept(expect, request.transaction_block.transaction_id)?;
            }
        } else if packet.id == DeclineFriendship::ID {
            // `HandlerDeclineFriendship` (LLClientView.cs 9169-9173), registered
            // async at 8548: the same field, and `null` for the folders the
            // accept's handler collects. `OnDenyFriendRequest` (775-802) deletes
            // both directions and messages the friend, and sends the caller
            // nothing.
            if let Ok(request) = packet.decode::<DeclineFriendship>() {
                self.request_friendship_decline(expect, request.transaction_block.transaction_id)?;
            }
        } else if packet.id == UpdateInventoryItem::ID {
            // `HandleUpdateInventoryItem` (LLClientView.cs 10479-10509) loops the
            // packet's `InventoryData` blocks, builds one `InventoryItemBase` per
            // block out of the fourteen fields it assigns, and raises
            // `OnUpdateInventoryItem` once per block with that block's own
            // `TransactionID` and `ItemID` (10505-10506); `Scene` subscribes it
            // (`Scene.cs` 3679) and `Scene.UpdateInventoryItem`
            // (`Scene.Inventory.cs` 1016-1166) runs once per invocation. So the
            // post carries every block in packet order and the worker writes one
            // update per block, in that order (Q912).
            //
            // Seven fields the block carries are read by no one and not carried:
            // the handler assigns no `CallbackID`, `CreatorID`, `OwnerID`,
            // `BaseMask`, `OwnerMask`, `Type` or `CRC` onto the item it builds,
            // and `Scene.UpdateInventoryItem` reads no `itemUpd.BasePermissions`
            // — every mask in its body is the *stored* item's (1071, 1105, 1109
            // and 1113) — nor looks at the viewer's checksum. `FolderID` is the
            // one field assigned and then dropped: 10498 puts it on
            // `itemUpd.Folder` and 1125-1126 has the move it would act on
            // commented out, so a viewer that renames an item into another
            // folder by editing it renames it and moves it nowhere.
            //
            // `NeedValidateIDs` already compared the packet's `AgentData` ids
            // with this circuit's, so the agent below is `expect.agent_id` and no
            // block carries an agent id of its own. Both counts are the wire
            // format's: `InventoryData` is a variable block list whose count is
            // one byte (`Reader::block_count`), so a packet holds at most 255
            // blocks, and each `Name` and `Description` is a `Variable 1` field
            // whose length is one byte (`Reader::var1`), so at most 255 bytes.
            // Neither count needs a bound of its own and neither gets a limit id.
            // The two strings go through `Util.FieldToString` (`Util.cs`
            // 1680-1740) the way 10490-10491 read them.
            if let Ok(request) = packet.decode::<UpdateInventoryItem>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::InventoryUpdate(ferroan_scene::inventory_ops::UpdateItems {
                        items: request
                            .inventory_data
                            .iter()
                            .map(|block| ferroan_scene::inventory_ops::UpdateItem {
                                id: block.item_id,
                                transaction_id: block.transaction_id,
                                folder: block.folder_id,
                                name: ferroan_protocol::field_to_string(&block.name),
                                description: ferroan_protocol::field_to_string(&block.description),
                                group_id: block.group_id,
                                group_owned: block.group_owned,
                                group_permissions: block.group_mask,
                                next_permissions: block.next_owner_mask,
                                everyone_permissions: block.everyone_mask,
                                creation_date: block.creation_date,
                                inv_type: block.inv_type,
                                sale_price: block.sale_price,
                                sale_type: block.sale_type,
                                flags: block.flags,
                            })
                            .collect(),
                    }),
                );
            }
        } else if packet.id == MoveInventoryItem::ID {
            // `HandleMoveInventoryItem` (LLClientView.cs 10525-10545) reads
            // every `InventoryData` block into an `InventoryItemBase` built
            // with `c.m_agentId` as its owner and raises `OnMoveInventoryItem`
            // once for the whole list; `Scene` subscribes it (`Scene.cs`
            // 3670-3690) and `Scene.MoveInventoryItem` (`Scene.Inventory.cs`
            // 1685-1700) makes the one `MoveItems` call and the read-backs
            // (Q854). `NeedValidateIDs` already compared the packet's two
            // `AgentData` ids with this circuit's, so the agent below is
            // `expect.agent_id` and no block carries an agent id of its own.
            //
            // Both counts are the wire format's: `InventoryData` is a variable
            // block list whose count is one byte (`Reader::block_count`), so a
            // packet holds at most 255 blocks, and each `NewName` is a
            // `Variable 1` field whose length is one byte (`Reader::var1`), so
            // at most 255 bytes. Neither needs a bound of its own and neither
            // gets a limit id. The name goes through `Util.FieldToString`
            // (`Util.cs` 1680-1740) the way the pin's handler reads it, and the
            // pin's own comment at 10540 records that a block with no name
            // yields the empty string, which the move still carries.
            if let Ok(request) = packet.decode::<MoveInventoryItem>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::InventoryMove(ferroan_scene::inventory_ops::MoveItems {
                        items: request
                            .inventory_data
                            .iter()
                            .map(|block| ferroan_scene::inventory_ops::MoveItem {
                                id: block.item_id,
                                folder: block.folder_id,
                                name: ferroan_protocol::field_to_string(&block.new_name),
                            })
                            .collect(),
                    }),
                );
            }
        } else if packet.id == CopyInventoryItem::ID {
            // `HandleCopyInventoryItem` (LLClientView.cs 10511-10523) loops the
            // `InventoryData` blocks and raises `OnCopyInventoryItem` once per
            // block with the five arguments it reads (10519-10521); `Scene`
            // subscribes it (`Scene.cs` 3680) and `Scene.CopyInventoryItem`
            // (`Scene.Inventory.cs` 1592-1645) runs once per invocation, so the
            // post carries every block in packet order and the worker copies one
            // item per block, in that order (Q912).
            //
            // `OldAgentID` is the one field of the three packets here that names
            // an agent the viewer chose, and it is carried to be **compared**
            // and never to be trusted: 1605 reads the source item with
            // `remoteClient.AgentId`, this circuit's own agent, and 1620-1623
            // only decide which of the two mask sets the copy takes. A viewer
            // that names another agent therefore reads nothing it does not own.
            //
            // `NeedValidateIDs` has already compared the packet's `AgentData` ids
            // with this circuit's. `InventoryData` is a variable block list whose
            // count is one byte, so at most 255 blocks, and `NewName` is a
            // `Variable 1` field of at most 255 bytes; neither count needs a bound
            // of its own. `NewName` goes through `Util.FieldToString` the way
            // 10521 reads it, and an empty one is the pin's "the source's name"
            // (1617-1618), which the worker resolves and not this.
            if let Ok(request) = packet.decode::<CopyInventoryItem>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::InventoryCopy(ferroan_scene::inventory_ops::CopyItems {
                        items: request
                            .inventory_data
                            .iter()
                            .map(|block| ferroan_scene::inventory_ops::CopyItem {
                                callback_id: block.callback_id,
                                old_agent_id: block.old_agent_id,
                                old_item_id: block.old_item_id,
                                new_folder_id: block.new_folder_id,
                                new_name: ferroan_protocol::field_to_string(&block.new_name),
                            })
                            .collect(),
                    }),
                );
            }
        } else if packet.id == RemoveInventoryItem::ID {
            // `HandleRemoveInventoryItem` (LLClientView.cs 10547-10559) reads
            // every `InventoryData.ItemID` into a `List<UUID>` and raises
            // `OnRemoveInventoryItem` once for the whole list; `Scene`
            // subscribes it (`Scene.cs` 3670-3690) and
            // `Scene.RemoveInventoryItem` (`Scene.Inventory.cs` 1855-1863)
            // makes the one `DeleteItems` call with `remoteClient.AgentId` as
            // its principal (Q855). `NeedValidateIDs` already compared the
            // packet's two `AgentData` ids with this circuit's, so the agent
            // below is `expect.agent_id` and no block carries an agent id of
            // its own.
            //
            // Nothing tests an id: a nil `ItemID` reaches `DeleteItems` and
            // matches no row there, so the post carries it as it came.
            // `InventoryData` is a variable block list whose count is one byte
            // (`Reader::block_count`), so a packet holds at most 255 of them
            // and this count needs no bound of its own.
            //
            // `folder_event` is `false` and not merely empty: 10549-10558 raise
            // the item event alone and never touch `OnRemoveInventoryFolder`, so
            // the worker makes no folder request for this packet whatever the
            // lists hold.
            if let Ok(request) = packet.decode::<RemoveInventoryItem>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::InventoryRemove(ferroan_scene::inventory_ops::RemoveItems {
                        folders: Vec::new(),
                        items: request
                            .inventory_data
                            .iter()
                            .map(|block| block.item_id)
                            .collect(),
                        folder_event: false,
                        item_event: true,
                    }),
                );
            }
        } else if packet.id == RemoveInventoryFolder::ID {
            // `HandleRemoveInventoryFolder` (10561-10573) is the same shape over
            // `FolderData.FolderID` and `OnRemoveInventoryFolder`, and
            // `Scene.RemoveInventoryFolder` (`Scene.Inventory.cs` 1871-1875)
            // makes the one `DeleteFolders` call. The pin's own comment there
            // records what the packet is for: a right-click on a folder already
            // in trash, choosing purge.
            if let Ok(request) = packet.decode::<RemoveInventoryFolder>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::InventoryRemove(ferroan_scene::inventory_ops::RemoveItems {
                        folders: request
                            .folder_data
                            .iter()
                            .map(|block| block.folder_id)
                            .collect(),
                        items: Vec::new(),
                        // 10562-10572 raise the folder event alone, and raise it
                        // with the list the `foreach` built — empty when the
                        // packet carried no `FolderData` block — so the worker
                        // spends the folder request on this bit and not on the
                        // list's length. The item leg is not raised at all: this
                        // handler builds no item list and never touches
                        // `OnRemoveInventoryItem`.
                        folder_event: true,
                        item_event: false,
                    }),
                );
            }
        } else if packet.id == RemoveInventoryObjects::ID {
            // `HandleRemoveInventoryObjects` (10575-10590) is the one packet
            // that raises both events, folders first and then items, reusing one
            // list between the two (10586 clears it). The pin runs the two scene
            // calls in that order on the packet's own handler thread, so the
            // post keeps the two lists separate and in their packet order and
            // the worker deletes folders before items.
            if let Ok(request) = packet.decode::<RemoveInventoryObjects>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::InventoryRemove(ferroan_scene::inventory_ops::RemoveItems {
                        folders: request
                            .folder_data
                            .iter()
                            .map(|block| block.folder_id)
                            .collect(),
                        items: request
                            .item_data
                            .iter()
                            .map(|block| block.item_id)
                            .collect(),
                        // Both events, so both legs run whatever their lists hold.
                        // 10581-10583 build the folder list before either event is
                        // raised, 10584 raises `OnRemoveInventoryFolder` with that
                        // list — the empty one included, since no line between
                        // 10577 and 10589 tests a list — then 10586 clears it,
                        // 10587-10588 build the item list and 10589 raises
                        // `OnRemoveInventoryItem` with it. The pin's connector
                        // catches nothing (`XInventoryServicesConnector.cs`
                        // 385-404), so a failed `DeleteFolders` throws out of
                        // 10584 and 10589 never runs: a worker that read the two
                        // lists instead of these bits deleted items behind a folder
                        // delete the pin attempted first and that may have failed
                        // (Q855's independent review).
                        folder_event: true,
                        item_event: true,
                    }),
                );
            }
        } else if packet.id == CreateInventoryItem::ID {
            // `HandleCreateInventoryItem` (LLClientView.cs 10411-10427) reads
            // the one `InventoryBlock`, checks the packet's own `AgentData`
            // against the session's at 10414-10415 and raises
            // `OnCreateNewInventoryItem` with the block's fields in the
            // handler's reading order and `Util.UnixTimeSinceEpoch()`
            // (`Util.cs` 1143) captured where the handler runs (10426). The
            // arm re-runs no id check of its own: the template gives the
            // message both ids (`message_template.msg` 6770-6772), so
            // `valid_packet_ids` on the arrival path has already dropped a
            // packet whose agent or session is not this circuit's, as the pin
            // drops one at `LLUDPServer.PacketReceived` (1327-1331) over
            // `NeedValidateIDs`. This decode is Ferroan's handler thread, so
            // the date is captured here. `Scene` subscribes the event
            // (`Scene.cs` 3670-3690) and `InventoryAccessModule.CreateNewInventoryItem`
            // (`InventoryAccessModule.cs` 162-302) runs the create and the
            // 267 answer that carries the callback id back (Q911).
            //
            // Both `Variable 1` fields are at most 255 bytes each
            // (`Reader::var1`'s one-byte length, so neither needs a bound of
            // its own) and go through `Util.FieldToString` (`Util.cs`
            // 1680-1740) the way the handler reads them. The wire's `Type`
            // and `InvType` are signed bytes and `WearableType` the unsigned
            // one; the pin's `ushort` and `short` casts round-trip them
            // unchanged.
            if let Ok(request) = packet.decode::<CreateInventoryItem>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::InventoryCreate(ferroan_scene::inventory_ops::CreateItem {
                        callback_id: request.inventory_block.callback_id,
                        folder_id: request.inventory_block.folder_id,
                        transaction_id: request.inventory_block.transaction_id,
                        next_owner_mask: request.inventory_block.next_owner_mask,
                        asset_type: request.inventory_block.type_,
                        inv_type: request.inventory_block.inv_type,
                        sub_type: request.inventory_block.wearable_type,
                        name: field_to_string(&request.inventory_block.name),
                        description: field_to_string(&request.inventory_block.description),
                        creation_date: SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_secs() as i32,
                    }),
                );
            }
        } else if packet.id == CreateInventoryFolder::ID {
            // `HandleCreateInventoryFolder` (LLClientView.cs 10372-10379)
            // reads the one `FolderData` block and raises
            // `OnCreateNewInventoryFolder` with the folder's id, the type as
            // a `ushort`, the name through `Util.FieldToString` and the
            // parent — no session or agent check of its own, because the
            // template gives the message both ids
            // (`crates/ferroan-protocol/message_template.msg` 6087-6089) and
            // `valid_packet_ids` on the arrival path already dropped a
            // mismatch, as `LLUDPServer.PacketReceived` (1327-1331) drops one
            // in the pin over `NeedValidateIDs`. `Scene` subscribes
            // the event (`Scene.cs` 3670-3690) and
            // `Scene.HandleCreateInventoryFolder`
            // (`Scene.PacketHandlers.cs` 639-649) adds the folder and warns
            // with the user's name and id when the service refuses (Q911).
            //
            // The name is a `Variable 1` field, at most 255 bytes.
            if let Ok(request) = packet.decode::<CreateInventoryFolder>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::InventoryFolder(ferroan_scene::inventory_ops::FolderOp::Create(
                        ferroan_scene::inventory_ops::FolderBlock {
                            folder_id: request.folder_data.folder_id,
                            parent_id: request.folder_data.parent_id,
                            type_code: request.folder_data.type_,
                            name: field_to_string(&request.folder_data.name),
                        },
                    )),
                );
            }
        } else if packet.id == UpdateInventoryFolder::ID {
            // `HandleUpdateInventoryFolder` (LLClientView.cs 10381-10396)
            // checks the event and the packet's own `AgentData` at
            // 10387-10388 and raises once per `FolderData` block;
            // `Scene.HandleUpdateInventoryFolder`
            // (`Scene.PacketHandlers.cs` 660-679) runs once per raise too,
            // reading each folder back before writing it. The post carries
            // the blocks in packet order and one job runs the walk (Q911).
            // Each name is a `Variable 1` field, at most 255 bytes.
            if let Ok(request) = packet.decode::<UpdateInventoryFolder>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::InventoryFolder(ferroan_scene::inventory_ops::FolderOp::Update(
                        request
                            .folder_data
                            .iter()
                            .map(|block| ferroan_scene::inventory_ops::FolderBlock {
                                folder_id: block.folder_id,
                                parent_id: block.parent_id,
                                type_code: block.type_,
                                name: field_to_string(&block.name),
                            })
                            .collect(),
                    )),
                );
            }
        } else if packet.id == MoveInventoryFolder::ID {
            // `HandleMoveInventoryFolder` (LLClientView.cs 10398-10409)
            // checks the event and raises once per `InventoryData` block —
            // no session or agent check of its own, and `AgentData.Stamp` is
            // unread by the pin: the template's own comment beside it
            // (`crates/ferroan-protocol/message_template.msg` 6122) asks
            // whether the server should re-timestamp children and nothing in
            // the raise or the scene method answers it.
            // `Scene.HandleMoveInventoryFolder` (`Scene.PacketHandlers.cs`
            // 681-696) reads each folder back and moves what it finds (Q911).
            if let Ok(request) = packet.decode::<MoveInventoryFolder>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::InventoryFolder(ferroan_scene::inventory_ops::FolderOp::Move(
                        request
                            .inventory_data
                            .iter()
                            .map(|block| ferroan_scene::inventory_ops::FolderMove {
                                folder_id: block.folder_id,
                                parent_id: block.parent_id,
                            })
                            .collect(),
                    )),
                );
            }
        } else if packet.id == PurgeInventoryDescendents::ID {
            // `HandlePurgeInventoryDescendents` (LLClientView.cs
            // 10473-10477) reads the one `InventoryData` block and raises,
            // running no check of its own — the template gives the message
            // both ids (`crates/ferroan-protocol/message_template.msg`
            // 6355-6357) and `valid_packet_ids` on the arrival path already
            // dropped a mismatch, as `LLUDPServer.PacketReceived` (1327-1331)
            // does in the pin over `NeedValidateIDs`.
            // `Scene.HandlePurgeInventoryDescendents`
            // (`Scene.PacketHandlers.cs` 703-718) runs `PurgeFolderAsync`
            // (720-735) on the thread pool, which empties the folder's
            // descendants and answers nothing; the connector's call carries
            // the folder's id alone (`XInventoryServicesConnector.cs`
            // 406-411) (Q911).
            if let Ok(request) = packet.decode::<PurgeInventoryDescendents>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::InventoryFolder(ferroan_scene::inventory_ops::FolderOp::Purge(
                        request.inventory_data.folder_id,
                    )),
                );
            }
        } else if packet.id == LinkInventoryItem::ID {
            // `HandleLinkInventoryItem` (LLClientView.cs 10429-10442) reads the
            // packet's one `InventoryBlock` — a `Single`, and not a variable list
            // (`message_template.msg` 9133) — and raises `OnLinkInventoryItem`
            // once (10432-10441); `Scene` subscribes it (`Scene.cs` 3672) and
            // `Scene.HandleLinkInventoryItem` (`Scene.Inventory.cs` 1804-1848)
            // runs that one invocation (Q912). Outfits are made of links, so
            // clothing depends on this packet.
            //
            // `TransactionID` is carried and dropped: 10434 passes it to the
            // scene method and the method never reads it, `CreateNewInventoryItem`'s
            // private core (1745-1786) taking no transaction argument, so a link
            // spends no asset transaction at the pin either. `Type` is the new
            // item's *asset* type and `InvType` its inventory type, and the two
            // are not interchangeable: 1839 passes `olditemID` as the new item's
            // asset id and `type` as its asset type, which is the shape the
            // viewer expects and the pin's own `<remarks>` at 1790-1793 records.
            //
            // `NeedValidateIDs` has already compared the packet's `AgentData` ids
            // with this circuit's. `Name` and `Description` are `Variable 1`
            // fields of at most 255 bytes each, so neither count needs a bound of
            // its own, and both go through `Util.FieldToString` the way
            // 10437-10438 read them.
            if let Ok(request) = packet.decode::<LinkInventoryItem>() {
                let block = &request.inventory_block;
                self.post_scene(
                    expect.agent_id,
                    SceneCall::InventoryLink(ferroan_scene::inventory_ops::LinkItem {
                        callback_id: block.callback_id,
                        folder_id: block.folder_id,
                        transaction_id: block.transaction_id,
                        old_item_id: block.old_item_id,
                        item_type: block.type_,
                        inv_type: block.inv_type,
                        name: ferroan_protocol::field_to_string(&block.name),
                        description: ferroan_protocol::field_to_string(&block.description),
                    }),
                );
            }
        } else if packet.id == ActivateGestures::ID {
            // `HandleActivateGestures` (LLClientView.cs 11504-11518) walks
            // `Data` and raises `OnActivateGesture` once per block; `Scene`
            // subscribes it (`Scene.cs` 3670-3690) and
            // `GesturesModule.ActivateGesture` (82-95) reads the row, sets bit 1
            // and writes it back per id (Q929). `NeedValidateIDs` already
            // compared the packet's two `AgentData` ids with this circuit's
            // (`valid_packet_ids` above, from the template's `IdCheck`), so the
            // agent below is `expect.agent_id` and no block carries an agent id
            // of its own.
            //
            // Only `ItemID` is carried, and that is the pin's answer and not a
            // lossy shortcut. The delegate is declared
            // `ActivateGesture(IClientAPI client, UUID gestureid, UUID assetId)`
            // (`IClientAPI.cs` 406) and invoked with `data[i].AssetID` first and
            // `data[i].ItemID` second (11514-11516), so positionally the name
            // `gestureid` carries the asset id; the one subscriber names them the
            // other way (`GesturesModule.cs` 82) and reads only its `gestureId`,
            // which is the packet's `ItemID`. C# invokes positionally, so the
            // pin is unaffected and the asset id is read and dropped — TB465,
            // recorded by Q865, and `docs/found/Q929.md` here. `GestureFlags`
            // (7003) is read by neither handler and is not carried either.
            //
            // A packet with no blocks posts nothing, which is what the pin's loop
            // does with an empty `data`. `Data` is a variable block list whose
            // count is one byte (`Reader::block_count`), so a packet holds at
            // most 255 of them and this count needs no bound of its own. Nothing
            // tests an id: a nil `ItemID` reaches `GetItem` and matches no row
            // there, and the module's null branch logs (93-94).
            if let Ok(request) = packet.decode::<ActivateGestures>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ActivateGestures(
                        request.data.iter().map(|block| block.item_id).collect(),
                    ),
                );
            }
        } else if packet.id == DeactivateGestures::ID {
            // `HandleDeactivateGestures` (11520-11532) is the same walk over the
            // same event with one argument, and `GesturesModule.DeactivateGesture`
            // (97-110) clears bit 1 at 104. This packet's block carries `ItemID`
            // and `GestureFlags` alone (`message_template.msg` 7018-7021), its
            // delegate is named consistently at both ends (`IClientAPI.cs` 408
            // against 11530 and `GesturesModule.cs` 97), and `GestureFlags` is
            // unread as it is above. The same 255-block bound and the same
            // nothing-tests-an-id rule apply.
            if let Ok(request) = packet.decode::<DeactivateGestures>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::DeactivateGestures(
                        request.data.iter().map(|block| block.item_id).collect(),
                    ),
                );
            }
        } else if packet.id == ObjectName::ID {
            // HandleObjectName does not check AgentData. NeedValidateIDs already did.
            if let Ok(request) = packet.decode::<ObjectName>() {
                let edits = request
                    .object_data
                    .iter()
                    .map(|block| (block.local_id, field_str(&block.name)))
                    .collect();
                self.post_scene(expect.agent_id, SceneCall::ObjectName(edits));
            }
        } else if packet.id == ObjectDescription::ID {
            // HandleObjectDescription does not check AgentData. NeedValidateIDs already did.
            if let Ok(request) = packet.decode::<ObjectDescription>() {
                let edits = request
                    .object_data
                    .iter()
                    .map(|block| (block.local_id, field_str(&block.description)))
                    .collect();
                self.post_scene(expect.agent_id, SceneCall::ObjectDescription(edits));
            }
        } else if packet.id == ObjectSaleInfo::ID {
            // HandleObjectSaleInfo (LLClientView.cs 11443–11457) invokes the
            // module once per block with the client's own agent and session,
            // never the packet's; NeedValidateIDs already dropped a mismatched
            // packet before the handler ran.
            if let Ok(request) = packet.decode::<ObjectSaleInfo>() {
                let blocks = request
                    .object_data
                    .iter()
                    .map(|block| (block.local_id, block.sale_type, block.sale_price))
                    .collect();
                self.post_scene(expect.agent_id, SceneCall::ObjectSaleInfo(blocks));
            }
        } else if packet.id == ObjectBuy::ID {
            // HandleObjectBuy (LLClientView.cs 11460–11477) invokes the
            // module's OnObjectBuy once per block with the packet's own
            // AgentData ids; NeedValidateIDs already dropped a packet whose
            // agent or session mismatched the circuit. The money module
            // ignores the group and hands the category to BuyObject, so the
            // post carries the category.
            if let Ok(request) = packet.decode::<ObjectBuy>() {
                let blocks = request
                    .object_data
                    .iter()
                    .map(|block| (block.object_local_id, block.sale_type, block.sale_price))
                    .collect();
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ObjectBuy {
                        category: request.agent_data.category_id,
                        blocks,
                    },
                );
            }
        } else if packet.id == ObjectDeselect::ID {
            // HandleObjectDeselect does not check AgentData. NeedValidateIDs already did.
            if let Ok(request) = packet.decode::<ObjectDeselect>() {
                let ids = request
                    .object_data
                    .iter()
                    .map(|block| block.object_local_id)
                    .collect();
                self.post_scene(expect.agent_id, SceneCall::ObjectDeselect(ids));
            }
        } else if packet.id == RezSingleAttachmentFromInv::ID {
            // `HandlerRezSingleAttachmentFromInv` (LLClientView.cs 9382–9387)
            // casts the packet and invokes `OnRezSingleAttachmentFromInv` with
            // the two `ObjectData` fields it reads, and unlike its neighbour at
            // 397 it carries no agent check of its own — the packet's `AgentData`
            // does that work, and the module's own presence test
            // (`AttachmentsModule.cs` 1435–1440) is the frame's, which answers
            // null for an agent it holds no presence for. Ferroan's circuit
            // decodes and posts either way and the frame body's own presence
            // test and enabled gate refuse, as the attach arm records.
            // NeedValidateIDs already checked the packet's agent and session:
            // 395 is `NotTrusted` and carries both
            // (`message_template.msg` 8540–8545).
            if let Ok(request) = packet.decode::<RezSingleAttachmentFromInv>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::RezSingleAttachmentFromInv(
                        request.object_data.item_id,
                        request.object_data.attachment_pt,
                    ),
                );
            }
        } else if packet.id == RezMultipleAttachmentsFromInv::ID {
            // `HandleRezMultipleAttachmentsFromInv` (LLClientView.cs
            // 9389–9400) returns while its event has no subscriber, then loops
            // `rez.ObjectData` into one `KeyValuePair<UUID, uint>` list and
            // invokes once, so one post carries every pair and not one per
            // block. `HeaderData.TotalObjects` is not read there and is not
            // carried here; the count byte that does precede the blocks is
            // decode's own, so an over-claimed one fails decode and the `if let
            // Ok` below posts nothing rather than posting a short batch. The
            // module's presence test (1447–1451) is the frame's, as above.
            // NeedValidateIDs already checked the packet's agent and session:
            // 396 is `NotTrusted` and carries both (`message_template.msg`
            // 8561–8566).
            if let Ok(request) = packet.decode::<RezMultipleAttachmentsFromInv>() {
                let items = request
                    .object_data
                    .iter()
                    .map(|block| (block.item_id, block.attachment_pt))
                    .collect();
                self.post_scene(
                    expect.agent_id,
                    SceneCall::RezMultipleAttachmentsFromInv(items),
                );
            }
        } else if packet.id == ObjectAttach::ID {
            // `HandleObjectAttach` (LLClientView.cs 9414–9422) invokes
            // `OnObjectAttach` once per packet with `ObjectData[0]` and no
            // later block, so a packet carrying two asks for one object and not
            // two — the opposite of `HandleObjectDrop`'s loop below, and the
            // template's own count is a `Variable` either way
            // (`message_template.msg` 2393–2407). Its `is null` guard (9416–
            // 9417) is the module's subscription, and Ferroan's circuit decodes
            // and posts either way with the frame body's own enabled gate
            // refusing, as the drop arm records. NeedValidateIDs already checked
            // the packet's agent and session: 112 is `NotTrusted` and carries
            // both (`message_template.msg` 2395–2401).
            if let Ok(request) = packet.decode::<ObjectAttach>()
                && let Some(block) = request.object_data.first()
            {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ObjectAttach {
                        local_id: block.object_local_id,
                        point: request.agent_data.attachment_point,
                    },
                );
            }
        } else if packet.id == ObjectDetach::ID {
            // `HandleObjectDetach` (LLClientView.cs 9424–9435) invokes
            // `OnObjectDetach` once per block with the client itself, the same
            // loop as `HandleObjectDrop` below, and its `is null` guard
            // (9426–9427) is the module's subscription: the attachments module
            // subscribes at `OnNewClient` only while it is registered
            // (`AttachmentsModule.cs` 87, 995–1002), so a disabled module
            // decodes nothing. Ferroan's circuit decodes and posts either way
            // and the frame body's own enabled gate refuses, which is the same
            // observable answer. NeedValidateIDs already checked the packet's
            // agent and session: 113 is `NotTrusted` and carries both
            // (`message_template.msg` 2411–2420).
            if let Ok(request) = packet.decode::<ObjectDetach>() {
                for block in &request.object_data {
                    self.post_scene(
                        expect.agent_id,
                        SceneCall::ObjectDetach(block.object_local_id),
                    );
                }
            }
        } else if packet.id == ObjectDrop::ID {
            // `HandleObjectDrop` (LLClientView.cs 9437–9448) invokes
            // `OnObjectDrop` once per block with the client itself, and its
            // `is null` guard (9439–9440) is the module's subscription: the
            // attachments module subscribes at `OnNewClient` only while it is
            // registered (`AttachmentsModule.cs` 87, 995–1002), so a disabled
            // module decodes nothing. Ferroan's circuit decodes and posts
            // either way and the frame body's own enabled gate refuses, which
            // is the same observable answer. NeedValidateIDs already checked
            // the packet's agent and session: 114 is `NotTrusted` and carries
            // both (`message_template.msg` 2426–2435).
            if let Ok(request) = packet.decode::<ObjectDrop>() {
                for block in &request.object_data {
                    self.post_scene(
                        expect.agent_id,
                        SceneCall::ObjectDrop(block.object_local_id),
                    );
                }
            }
            // `DetachAttachmentIntoInv` (397, Q571h) is placed here rather than
            // in id order because it belongs to the same three subscriptions:
            // `SubscribeToClientEvents` (`AttachmentsModule.cs` 995–1003) takes
            // `OnObjectDetach` at 1000, `OnDetachAttachmentIntoInv` at 1001 and
            // `OnObjectDrop` at 1002, and the arm reads the same way.
        } else if packet.id == DetachAttachmentIntoInv::ID {
            // `HandleDetachAttachmentIntoInv` (LLClientView.cs 9402–9412) is the
            // one handler on this circuit that checks the agent itself, and it
            // must: 397 carries no `AgentData` block (`message_template.msg`
            // 8589–8595), only `ObjectData`, so the template's id check finds no
            // offsets for it and `valid_packet_ids` lets it through unchecked.
            // A mismatched agent posts nothing, as 9409 returns. Its `is
            // null` guard (9404–9405) is the module's subscription and Ferroan's
            // frame body refuses on its own enabled gate, as the two arms above
            // record. The item id is a UUID and the frame matches it against the
            // worn group's `FromItemID` (`AttachmentsModule.cs` 1525–1531).
            if let Ok(request) = packet.decode::<DetachAttachmentIntoInv>()
                && request.object_data.agent_id == expect.agent_id
            {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::DetachAttachmentIntoInv(request.object_data.item_id),
                );
            }
        } else if packet.id == MultipleObjectUpdate::ID {
            // HandleMultipleObjUpdate does not check AgentData. NeedValidateIDs already did.
            if let Ok(request) = packet.decode::<MultipleObjectUpdate>() {
                let edits = request
                    .object_data
                    .iter()
                    .map(|block| ObjectEdit {
                        local_id: block.object_local_id,
                        kind: block.type_,
                        data: block.data.clone(),
                    })
                    .collect();
                self.post_scene(expect.agent_id, SceneCall::MultipleObjectUpdate(edits));
            }
        } else if packet.id == ObjectImage::ID {
            // HandleObjectImage ignores MediaURL. A sequence that is not newer
            // for that local id is dropped. The map resets after 30 seconds.
            if let Ok(request) = packet.decode::<ObjectImage>() {
                let now = self.image_seq.now_ms();
                let mut edits = Vec::new();
                for block in &request.object_data {
                    if self
                        .image_seq
                        .accept(now, block.object_local_id, packet.sequence)
                    {
                        edits.push(AppearanceUpdate::Texture {
                            local_id: block.object_local_id,
                            bytes: block.texture_entry.clone(),
                        });
                    }
                }
                if !edits.is_empty() {
                    self.post_scene(expect.agent_id, SceneCall::PrimAppearance(edits));
                }
            }
        } else if packet.id == ObjectShape::ID {
            if let Ok(request) = packet.decode::<ObjectShape>() {
                let edits = request
                    .object_data
                    .iter()
                    .map(|block| AppearanceUpdate::Shape {
                        local_id: block.object_local_id,
                        fields: ShapeUpdate {
                            path_begin: block.path_begin,
                            path_end: block.path_end,
                            path_scale_x: block.path_scale_x,
                            path_scale_y: block.path_scale_y,
                            path_shear_x: block.path_shear_x,
                            path_shear_y: block.path_shear_y,
                            path_skew: block.path_skew,
                            profile_begin: block.profile_begin,
                            profile_end: block.profile_end,
                            path_curve: block.path_curve,
                            profile_curve: block.profile_curve,
                            profile_hollow: block.profile_hollow,
                            path_radius_offset: block.path_radius_offset,
                            path_revolutions: block.path_revolutions,
                            path_taper_x: block.path_taper_x,
                            path_taper_y: block.path_taper_y,
                            path_twist: block.path_twist,
                            path_twist_begin: block.path_twist_begin,
                        },
                    })
                    .collect();
                self.post_scene(expect.agent_id, SceneCall::PrimAppearance(edits));
            }
        } else if packet.id == ObjectExtraParams::ID {
            if let Ok(request) = packet.decode::<ObjectExtraParams>() {
                let edits = request
                    .object_data
                    .iter()
                    .map(|block| AppearanceUpdate::Extra {
                        local_id: block.object_local_id,
                        kind: block.param_type,
                        in_use: block.param_in_use,
                        data: block.param_data.clone(),
                    })
                    .collect();
                self.post_scene(expect.agent_id, SceneCall::PrimAppearance(edits));
            }
        } else if packet.id == ObjectClickAction::ID {
            if let Ok(request) = packet.decode::<ObjectClickAction>() {
                let edits = request
                    .object_data
                    .iter()
                    .map(|block| AppearanceUpdate::Click {
                        local_id: block.object_local_id,
                        action: block.click_action,
                    })
                    .collect();
                self.post_scene(expect.agent_id, SceneCall::PrimAppearance(edits));
            }
        } else if packet.id == ObjectMaterial::ID {
            if let Ok(request) = packet.decode::<ObjectMaterial>() {
                let edits = request
                    .object_data
                    .iter()
                    .map(|block| AppearanceUpdate::Material {
                        local_id: block.object_local_id,
                        material: block.material,
                    })
                    .collect();
                self.post_scene(expect.agent_id, SceneCall::PrimAppearance(edits));
            }
        } else if packet.id == ObjectFlagUpdate::ID {
            // HandleObjectFlagUpdate does not check the session again. casts_shadows is unused.
            if let Ok(request) = packet.decode::<ObjectFlagUpdate>() {
                let extra = request
                    .extra_physics
                    .first()
                    .map(|block| ExtraPhysicsUpdate {
                        shape_type: block.physics_shape_type,
                        density: block.density,
                        friction: block.friction,
                        restitution: block.restitution,
                        gravity_multiplier: block.gravity_multiplier,
                    });
                self.post_scene(
                    expect.agent_id,
                    SceneCall::PrimFlags(FlagUpdate {
                        local_id: request.agent_data.object_local_id,
                        use_physics: request.agent_data.use_physics,
                        temporary: request.agent_data.is_temporary,
                        phantom: request.agent_data.is_phantom,
                        extra,
                    }),
                );
            }
        } else if packet.id == ObjectPermissions::ID {
            // HandleObjectPermissionsUpdate drops a mismatched agent or session.
            // HeaderData.Override is unused. An empty object list posts nothing.
            if let Ok(request) = packet.decode::<ObjectPermissions>()
                && same_agent(
                    request.agent_data.agent_id,
                    request.agent_data.session_id,
                    expect,
                )
                && !request.object_data.is_empty()
            {
                let edits = request
                    .object_data
                    .iter()
                    .map(|block| PermissionUpdate {
                        local_id: block.object_local_id,
                        field: block.field,
                        set: block.set,
                        mask: block.mask,
                    })
                    .collect();
                self.post_scene(expect.agent_id, SceneCall::PrimPermissions(edits));
            }
        } else if packet.id == ObjectLink::ID {
            // HandleObjectLink does not check AgentData. NeedValidateIDs
            // already did.
            if let Ok(request) = packet.decode::<ObjectLink>()
                && request.object_data.len() > 1
            {
                let mut blocks = request
                    .object_data
                    .iter()
                    .map(|block| block.object_local_id);
                // `blocks.next` cannot fail past the length guard above.
                let parent = blocks.next().unwrap_or(0);
                let children = blocks.collect();
                self.post_scene(expect.agent_id, SceneCall::ObjectLink { parent, children });
            }
        } else if packet.id == ObjectDelink::ID {
            // HandleObjectDelink passes every id, the first not necessarily
            // the root. It does not check AgentData. NeedValidateIDs already
            // did.
            if let Ok(request) = packet.decode::<ObjectDelink>() {
                let ids = request
                    .object_data
                    .iter()
                    .map(|block| block.object_local_id)
                    .collect();
                self.post_scene(expect.agent_id, SceneCall::ObjectDelink(ids));
            }
        } else if packet.id == ObjectGrab::ID {
            // HandleObjectGrab converts every SurfaceInfo block and the
            // region's ProcessObjectGrab takes the first only
            // (`Scene.PacketHandlers.cs` 328-330). The general id check
            // covered the agent and the session, as it does every
            // AgentData-carrying packet on this circuit.
            if let Ok(request) = packet.decode::<ObjectGrab>() {
                let surface = request.surface_info.first().map(|block| {
                    object_surface(
                        block.uv_coord,
                        block.st_coord,
                        block.face_index,
                        block.position,
                        block.normal,
                        block.binormal,
                    )
                });
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ObjectGrab {
                        local_id: request.object_data.local_id,
                        surface,
                    },
                );
            }
        } else if packet.id == ObjectGrabUpdate::ID {
            // HandleObjectGrabUpdate converts every SurfaceInfo block and
            // ProcessObjectGrabUpdate takes the first only. The packet's
            // GrabOffsetInitial and TimeSinceLast ride to the movement the
            // pin runs here and this row leaves out, so the arm does not
            // carry them.
            if let Ok(request) = packet.decode::<ObjectGrabUpdate>() {
                let surface = request.surface_info.first().map(|block| {
                    object_surface(
                        block.uv_coord,
                        block.st_coord,
                        block.face_index,
                        block.position,
                        block.normal,
                        block.binormal,
                    )
                });
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ObjectGrabUpdate {
                        object_id: request.object_data.object_id,
                        grab_position: [
                            request.object_data.grab_position.x,
                            request.object_data.grab_position.y,
                            request.object_data.grab_position.z,
                        ],
                        surface,
                    },
                );
            }
        } else if packet.id == ObjectDeGrab::ID {
            // HandleObjectDeGrab converts every SurfaceInfo block and
            // ProcessObjectDeGrab takes the first only
            // (`Scene.PacketHandlers.cs` 411-413).
            if let Ok(request) = packet.decode::<ObjectDeGrab>() {
                let surface = request.surface_info.first().map(|block| {
                    object_surface(
                        block.uv_coord,
                        block.st_coord,
                        block.face_index,
                        block.position,
                        block.normal,
                        block.binormal,
                    )
                });
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ObjectDeGrab {
                        local_id: request.object_data.local_id,
                        surface,
                    },
                );
            }
        } else if packet.id == ObjectSpinStart::ID {
            // HandleObjectSpinStart checks the packet's session and agent and
            // invokes OnSpinStart with the ObjectID alone. The general id check
            // covered the two ids, as it does the three grab packets'.
            if let Ok(request) = packet.decode::<ObjectSpinStart>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ObjectSpinStart {
                        object_id: request.object_data.object_id,
                    },
                );
            }
        } else if packet.id == ObjectSpinUpdate::ID {
            // HandleObjectSpinUpdate checks neither id and passes the
            // packet's own quaternion on; GetAxisAngle's result is only a
            // commented-out log line, so the arm reads the field the handler
            // reads. The general id check is the template's, not the handler's.
            if let Ok(request) = packet.decode::<ObjectSpinUpdate>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ObjectSpinUpdate {
                        object_id: request.object_data.object_id,
                        rotation: request.object_data.rotation.to_array(),
                    },
                );
            }
        } else if packet.id == ObjectSpinStop::ID {
            // HandleObjectSpinStop checks the two ids as HandleObjectSpinStart
            // does.
            if let Ok(request) = packet.decode::<ObjectSpinStop>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ObjectSpinStop {
                        object_id: request.object_data.object_id,
                    },
                );
            }
        } else if packet.id == ObjectDuplicate::ID {
            // HandleObjectDuplicate folds the packet's group through the
            // client's membership cache; the frame repeats the fold from its
            // login membership map. It does not check AgentData.
            // NeedValidateIDs already did.
            if let Ok(request) = packet.decode::<ObjectDuplicate>() {
                let offset = request.shared_data.offset;
                let local_ids = request
                    .object_data
                    .iter()
                    .map(|block| block.object_local_id)
                    .collect();
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ObjectDuplicate {
                        group_id: request.agent_data.group_id,
                        offset: [offset.x, offset.y, offset.z],
                        flags: request.shared_data.duplicate_flags,
                        local_ids,
                    },
                );
            }
        } else if packet.id == ObjectOwner::ID {
            // HandleObjectOwner (`LLClientView.cs` 11536–11547) reads the
            // header's `OwnerID` and `GroupID` and collects every
            // `ObjectData.ObjectLocalID`. Unlike `HandleParcelDeedToGroup`
            // (12128–12129) it returns on no groups module, so the arm posts
            // whenever the scene is installed; its registration at 8660 carries
            // the table's `doasync` flag, as `UseCircuitCode`'s does, and the
            // pin runs it on the client's async job queue. It checks no
            // AgentData id: NeedValidateIDs already did. The list rides the
            // format's u8 count, so the post copies at most 255 ids and keeps
            // the packet's duplicates, which the frame's second walk sends
            // twice as the pin does.
            if let Ok(request) = packet.decode::<ObjectOwner>() {
                let local_ids = request
                    .object_data
                    .iter()
                    .map(|block| block.object_local_id)
                    .collect();
                self.post_scene(
                    expect.agent_id,
                    SceneCall::ObjectOwner {
                        owner_id: request.header_data.owner_id,
                        group_id: request.header_data.group_id,
                        local_ids,
                    },
                );
            }
        } else if packet.id == SoundTrigger::ID {
            // HandleSoundTrigger (`LLClientView.cs` 9516–9525) reads the
            // sound, the gain, the position and the handle, and substitutes
            // the circuit's own agent id for the owner, object and parent, so
            // those three never reach the frame. The template marks this
            // message NotTrusted and `NeedValidateIDs` is false, so no id
            // check ran above and none runs here, as in the pin.
            if let Ok(trigger) = packet.decode::<SoundTrigger>() {
                let position = trigger.sound_data.position;
                self.post_scene(
                    expect.agent_id,
                    SceneCall::SoundTrigger {
                        sound_id: trigger.sound_data.sound_id,
                        gain: trigger.sound_data.gain,
                        position: [position.x, position.y, position.z],
                        handle: trigger.sound_data.handle,
                    },
                );
            }
        } else if packet.id == AgentWearablesRequest::ID {
            if packet.decode::<AgentWearablesRequest>().is_ok() {
                self.note_wearables(expect);
            }
        } else if packet.id == AgentCachedTexture::ID {
            self.answer_cached_texture(expect, packet)?;
        } else if packet.id == AgentSetAppearance::ID {
            if let Ok(appearance) = packet.decode::<AgentSetAppearance>() {
                self.forward_set_appearance(expect, &appearance);
            }
        } else if packet.id == AgentIsNowWearing::ID {
            // `HandlerAgentIsNowWearing` (`LLClientView.cs` 9364-9380, Q917):
            // the rows become one post, and the frame folds them into the
            // stored outfit. The template marks this message NotTrusted, and
            // `NeedValidateIDs` is true because its `AgentData` block carries
            // both ids, so `valid_packet_ids` above has already checked them
            // against this circuit.
            if let Ok(wearing) = packet.decode::<AgentIsNowWearing>() {
                self.forward_now_wearing(expect, &wearing);
            }
        } else if packet.id == EconomyDataRequest::ID {
            // `HandleEconomyDataRequest` (LLClientView.cs 11432–11435) reads
            // no field: the event carries the client alone. An unregistered
            // money module left no subscriber, and the frame answers nothing.
            self.post_scene(expect.agent_id, SceneCall::EconomyDataRequest);
        } else if packet.id == MoneyBalanceRequest::ID {
            if let Ok(request) = packet.decode::<MoneyBalanceRequest>() {
                // `LLUDPServer` dropped a packet whose ids disagree with the
                // circuit's before the event (1327–1330,
                // `NeedValidateIDs`); `valid_packet_ids` above did the same.
                // The module still compares the ids it is given
                // (SampleMoneyModule.cs 329).
                self.post_scene(
                    expect.agent_id,
                    SceneCall::MoneyBalance {
                        client_session: expect.session_id,
                        request_agent: request.agent_data.agent_id,
                        request_session: request.agent_data.session_id,
                        transaction_id: request.money_data.transaction_id,
                    },
                );
            }
        } else if packet.id == RequestPayPrice::ID {
            // `HandleRequestPayPrice` (LLClientView.cs 11437–11441) reads
            // only `ObjectData.ObjectID` and fires the event with it. The
            // packet carries no agent ids and sets no `NeedValidateIDs`
            // (libopenmetaverse `_Packets_.cs` 28597–28608), so
            // `valid_packet_ids` above does not touch it either.
            if let Ok(request) = packet.decode::<RequestPayPrice>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::RequestPayPrice {
                        object_id: request.object_data.object_id,
                    },
                );
            }
        } else if packet.id == AgentDataUpdateRequest::ID {
            // `GroupsModule.OnAgentDataUpdateRequest` answers with the active
            // group only when the module loaded; the shipped configuration
            // leaves it unregistered and the packet goes unanswered. The
            // bridge runs on a spawned task, as C#'s async registration does.
            if let Ok(request) = packet.decode::<AgentDataUpdateRequest>() {
                self.request_agent_data_update(expect, &request)?;
            }
        } else if packet.id == ActivateGroup::ID {
            // `HandleActivateGroup` (LLClientView.cs 11806-11813): the module's
            // null test is the region's, which answers no group and no packet
            // when no connector is registered, and the handler reads nothing
            // from the packet beyond `AgentData.GroupID`. Registered async at
            // 8680, so the bridge runs off this loop.
            if let Ok(request) = packet.decode::<ActivateGroup>() {
                self.request_group_activate(expect, &request)?;
            }
        } else if packet.id == GroupMembersRequest::ID {
            // `HandleGroupMembersRequest` (LLClientView.cs 11941-11985): the
            // module-null return is the region's, the packet's `GroupData.GroupID`
            // is the only id the handler reads, and it tests **no permission of
            // any kind** — no membership, no power, no god gate — so every viewer
            // with a circuit may ask for any group's whole member list. That is
            // the pin's behaviour and not an omission here; `docs/found/Q762.md`
            // records it. Registered async at 8683, so the bridge runs off this
            // loop and the reply's blocks of 25 are cut where the answer lands.
            if let Ok(request) = packet.decode::<GroupMembersRequest>() {
                self.request_group_members(expect, &request)?;
            }
        } else if packet.id == GroupProfileRequest::ID {
            // `HandleGroupProfileRequest` (11881-11939): the ten-second rule is
            // this circuit's state and is read and written before the bridge is
            // spawned. Registered async at 8682.
            if let Ok(request) = packet.decode::<GroupProfileRequest>() {
                self.request_group_profile(expect, &request)?;
            }
        } else if packet.id == GroupTitlesRequest::ID {
            // `HandleGroupTitlesRequest` (11846-11876): the reply echoes the
            // packet's own ids, so both ride the bridge to the serve loop.
            // Registered async at 8681.
            if let Ok(request) = packet.decode::<GroupTitlesRequest>() {
                self.request_group_titles(expect, &request)?;
            }
        } else if packet.id == GroupNoticesListRequest::ID {
            // `HandleGroupNoticesListRequest` (LLClientView.cs 12135-12167):
            // the module's null test is the region's, and the handler reads
            // nothing from the packet beyond `Data.GroupID`. Registered async at
            // 8691, so the bridge runs off this loop.
            if let Ok(request) = packet.decode::<GroupNoticesListRequest>() {
                self.request_group_notices_list(expect, &request)?;
            }
        } else if packet.id == GroupNoticeRequest::ID {
            // `HandleGroupNoticeRequest` (12169-12176): the same module test,
            // and the handler reads `Data.GroupNoticeID` alone. Registered async
            // at 8692. The answer is not a packet — the region sends the (37)
            // instant message itself — so this post carries the notice id and
            // comes back with [`SceneReply::Applied`].
            if let Ok(request) = packet.decode::<GroupNoticeRequest>() {
                self.request_group_notice(expect, &request)?;
            }
        } else if packet.id == UUIDGroupNameRequest::ID {
            // `HandleUUIDGroupNameRequest` (8967-8981): the module's event test
            // is the region's, and the packet carries no agent ids, so
            // `valid_packet_ids` checks nothing here and the pin checks nothing
            // either. The block list is bounded before the bridge is spawned.
            if let Ok(request) = packet.decode::<UUIDGroupNameRequest>() {
                self.request_group_names(expect, &request)?;
            }
        } else if packet.id == CreateGroupRequest::ID {
            // `HandleCreateGroupRequest` (LLClientView.cs 12070-12086): the
            // module's null test is the region's, which answers no packet when
            // no connector is registered, and the handler reads the eight
            // `GroupData` fields and hands the requester's own agent id from
            // the circuit. `AgentData` carries both ids, so `valid_packet_ids`
            // ran above as it does for every message C# `Packet.ValidIDs`
            // covers. Registered async at 8686, so the bridge runs off this
            // loop. The name is a `Variable 1` field and the charter a
            // `Variable 2` one, so each is bounded by the packet that carries
            // it and no bound of this circuit's own is needed — as the (261)
            // arm below records for its own `Variable` list.
            if let Ok(request) = packet.decode::<CreateGroupRequest>() {
                self.request_group_create(expect, &request)?;
            }
        } else if packet.id == UpdateGroupInfo::ID {
            // `HandleUpdateGroupInfo` (12088-12103): the same shape with the
            // `GroupID` in place of the `Name`, registered async at 8687. The
            // charter is a `Variable 2` field, bounded by the packet as above.
            if let Ok(request) = packet.decode::<UpdateGroupInfo>() {
                self.request_group_update(expect, &request)?;
            }
        } else if packet.id == SetGroupAcceptNotices::ID {
            // `HandleSetGroupAcceptNotices` (12105-12115): the three fields
            // the module stores, registered async at 8688. The packet is
            // `Unencoded` and carries no variable field, and the module sends
            // no packet for it, so the bridge's answer is the pin's own
            // silence and the serve loop queues nothing.
            if let Ok(request) = packet.decode::<SetGroupAcceptNotices>() {
                self.request_group_accept_notices(expect, &request)?;
            }
        } else if packet.id == GroupAccountDetailsRequest::ID {
            // `HandleGroupAccountDetailsRequest` (LLClientView.cs
            // 11827-11831): the handler reads `AgentData.GroupID` and
            // `MoneyData.RequestID` and invokes
            // `OnGroupAccountDetailsRequest`, which no module subscribes at
            // Pin10 `7dbaf74dd6` — the pin's answer to the (355) is silence,
            // with or without a money server, and the three `Send*` methods
            // that would break that silence are dead (1613, 1636 and 1669,
            // none called). Registered async at 8702. `AgentData` carries
            // both ids, so `valid_packet_ids` ran above as it does for every
            // message C# `Packet.ValidIDs` covers. The post carries the two
            // ids the event would have been given; the region answers nothing.
            if let Ok(request) = packet.decode::<GroupAccountDetailsRequest>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::GroupAccountDetails {
                        group: request.agent_data.group_id,
                        request_id: request.money_data.request_id,
                    },
                );
            }
        } else if packet.id == GroupAccountSummaryRequest::ID {
            // `HandleGroupAccountSummaryRequest` (11833-11837): the handler
            // reads `AgentData.GroupID` alone — the `MoneyData` block's three
            // fields never ride the event — and invokes
            // `OnGroupAccountSummaryRequest`, unsubscribed at Pin10 as the
            // other four are; `SendGroupAccountingSummary` (1636) is dead.
            // Registered async at 8703.
            if let Ok(request) = packet.decode::<GroupAccountSummaryRequest>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::GroupAccountSummary(request.agent_data.group_id),
                );
            }
        } else if packet.id == GroupAccountTransactionsRequest::ID {
            // `HandleGroupTransactionsDetailsRequest` (11839-11844): the two
            // ids for `OnGroupAccountTransactionsRequest`, unsubscribed at
            // Pin10; `SendGroupTransactionsSummaryDetails` (1669) is dead.
            // Registered async at 8704.
            if let Ok(request) = packet.decode::<GroupAccountTransactionsRequest>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::GroupAccountTransactions {
                        group: request.agent_data.group_id,
                        request_id: request.money_data.request_id,
                    },
                );
            }
        } else if packet.id == GroupActiveProposalsRequest::ID {
            // `HandleGroupActiveProposalsRequest` (11821-11825):
            // `GroupData.GroupID` and `TransactionData.TransactionID` for
            // `OnGroupActiveProposalsRequest`, unsubscribed at Pin10;
            // `SendGroupActiveProposals` (1496) is commented out "not in use
            // and broken". Registered async at 8706.
            if let Ok(request) = packet.decode::<GroupActiveProposalsRequest>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::GroupActiveProposals {
                        group: request.group_data.group_id,
                        transaction_id: request.transaction_data.transaction_id,
                    },
                );
            }
        } else if packet.id == GroupVoteHistoryRequest::ID {
            // `HandleGroupVoteHistoryRequest` (11815-11819): the two ids for
            // `OnGroupVoteHistoryRequest`, unsubscribed at Pin10;
            // `SendGroupVoteHistory` (1552) is commented out "not in use and
            // broken". Registered async at 8707.
            if let Ok(request) = packet.decode::<GroupVoteHistoryRequest>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::GroupVoteHistory {
                        group: request.group_data.group_id,
                        transaction_id: request.transaction_data.transaction_id,
                    },
                );
            }
        } else if packet.id == GenericMessage::ID {
            // `HandleGenericMessage` (LLClientView.cs 8983-9014): registered
            // async at 8536, so the method runs on the client's
            // `m_asyncPacketProcess` job queue and the bridge does the same. The
            // handler table is the client's own and a module fills it at
            // `OnNewClient`, so a method the table does not hold is the pin's
            // dictionary miss and an empty table is its `Count == 0` early
            // return; [`State::request_generic`] posts nothing for either.
            // `AgentData` carries both ids, so the check above ran as it does
            // for every message C# `Packet.ValidIDs` covers.
            //
            // The pin runs that lookup once, over the one dictionary every module
            // fills, and Ferroan holds two parts of it: Q862's presence method
            // and Q860's four `UserProfileModule` methods (Q860, row P5.107).
            // They are asked for in turn and hold no name in common, so a
            // message reaches at most one of them, and a name in neither is the
            // pin's dictionary miss and posts nothing — `autopilot`, registered
            // at 8759, is one such method here and not in Ferroan at all.
            if let Ok(message) = packet.decode::<GenericMessage>() {
                self.request_generic(expect, &message)?;
                self.request_profile_message(&message)?;
            }
            // Q861: the four profile writes whose whole handler is one
            // JSON-RPC call to the same endpoint. They ride the same worker and
            // the same bound as the (261) above, because in the pin they are on
            // the same engine: all eight write events are registered
            // `doAsync: true` on `m_asyncPacketProcess` (`LLClientView.cs`
            // 8544, 8570, 8713, 8714, 8723, 8725, 8727 and 8728) and that engine
            // runs one job at a time (`JobEngine.cs` 71, 75-81). The packet's
            // ids already matched this circuit — `valid_packet_ids` ran first, as
            // the pin's `NeedValidateIDs` check (`LLUDPServer.cs` 1327-1331) runs
            // it before the handler — and every one of the four carries both ids
            // in its `AgentData` block.
            //
            // The subject of each write is the circuit's agent and not the
            // packet's `AgentData.AgentID`: the pin takes it from
            // `remoteClient.AgentId` in the module (`UserProfileModule.cs`
            // 854, 1354, 1454 and 1491) and never reads the packet's copy, which
            // `valid_packet_ids` has already proved is this circuit's.
            //
            // The three of the four whose handler has no null-guard on its event
            // (`HandleClassifiedDelete` 12323, `HandlePickDelete` 12371 and
            // `HandleAvatarNotesUpdate` 12408) parse the packet and invoke
            // nothing when no module is subscribed; `HandleUpdateUserInfo`
            // (9556-9560) returns first. Both reach the same answer, and the
            // region's `registered()` test is where that answer is made here.
        } else if packet.id == AvatarNotesUpdate::ID {
            // `HandleAvatarNotesUpdate` (`LLClientView.cs` 12408-12414): the
            // target and the notes off `Data`, the notes through
            // `Utils.BytesToString`, which keeps an embedded NUL and drops one
            // trailing one ([`message_str`]) and cuts nothing. The pin's handler
            // raises no alert of its own; the module's `NotesUpdate` (1440-1470)
            // does, from two sources — the service's `false` at 1466-1467 and,
            // for a root NPC and on no `false` at all, the guard at 1445-1450
            // whose alert is 1448.
            if let Ok(request) = packet.decode::<AvatarNotesUpdate>() {
                self.request_profile_write(SceneCall::AvatarNotesUpdate(SceneAvatarNotes {
                    target: request.data.target_id,
                    notes: message_str(&request.data.notes),
                }))?;
            }
        } else if packet.id == ClassifiedDelete::ID {
            // `HandleClassifiedDelete` (12323-12329): the classified id off
            // `Data`, and nothing else — the pin passes no owner with it, and the
            // module's `ClassifiedDelete` (828-860) sends the id to the service
            // as it stands.
            if let Ok(request) = packet.decode::<ClassifiedDelete>() {
                self.request_profile_write(SceneCall::ClassifiedDelete(
                    request.data.classified_id,
                ))?;
            }
        } else if packet.id == ClassifiedInfoRequest::ID {
            // `HandleClassifiedInfoRequest` (`LLClientView.cs` 12289-12295):
            // registered async at 8712, so the handler runs on the client's
            // `m_asyncPacketProcess` job queue and the bridge does the same. The
            // handler casts the packet and reads one cell — `Data.ClassifiedID`
            // — and raises `OnClassifiedInfoRequest`, which
            // `UserProfileModule.ClassifiedInfoRequest` (609-686) answers. The
            // packet's own `AgentData.AgentID` is left to the same-agent check
            // above, as for the (46), and its `SessionID` to no one.
            //
            // `request_profile_write` and not a post of its own: the module's
            // handler does work off the frame thread — the two cache locks at
            // 614-628 and 631-648 and the service call at 657 — so this is the
            // (399)'s route and not the (169)'s, and it shares the Q861 four's
            // queue and bound.
            if let Ok(request) = packet.decode::<ClassifiedInfoRequest>() {
                self.request_profile_write(SceneCall::ClassifiedInfoRequest(
                    request.data.classified_id,
                ))?;
            }
        } else if packet.id == PickDelete::ID {
            // `HandlePickDelete` (12371-12375): the pick id off `Data`. The
            // module's `PickDelete` (1352-1383) is the one of the four that
            // answers a packet when the call lands.
            if let Ok(request) = packet.decode::<PickDelete>() {
                self.request_profile_write(SceneCall::PickDelete(request.data.pick_id))?;
            }
        } else if packet.id == UpdateUserInfo::ID {
            // `HandleUpdateUserInfo` (9556-9568): `IMViaEMail` straight off
            // `UserData`, and `DirectoryVisibility` through `Utils.BytesToString`
            // and compared with the literal `"hidden"` (9564), so the bool the
            // module receives is `true` for every text but that one. The
            // comparison runs here and not on the region side because the pin
            // runs it in the client stack, before the event.
            if let Ok(request) = packet.decode::<UpdateUserInfo>() {
                let visibility = message_str(&request.user_data.directory_visibility);
                self.request_profile_write(SceneCall::UpdateUserInfo(SceneUserInfo {
                    im_via_email: request.user_data.im_via_e_mail,
                    visible: visibility != "hidden",
                }))?;
            }
        } else if packet.id == UserInfoRequest::ID {
            // `HandleUserInfoRequest` (`LLClientView.cs` 9544-9554): registered
            // async at 8569, so the handler runs on the client's
            // `m_asyncPacketProcess` job queue and the bridge does the same. The
            // handler reads neither of the packet's two ids — it takes
            // `Packet _` and passes the client alone — and raises
            // `OnUserInfoRequest`, which `UserProfileModule.UserPreferencesRequest`
            // (1515-1533) answers from the profile service.
            self.request_user_info()?;
        } else if packet.id == AvatarPropertiesRequest::ID {
            // `HandleAvatarPropertiesRequest` (`LLClientView.cs` 9060-9064):
            // registered async at 8542, so the handler runs on the client's
            // `m_asyncPacketProcess` job queue and the bridge does the same. The
            // handler reads the packet's `AgentData.AvatarID` and nothing else —
            // not the `AgentID` beside it, which the same-agent check above has
            // already run as it does for every message `Packet.ValidIDs` covers —
            // and raises `OnRequestAvatarProperties`, which
            // `UserProfileModule.RequestAvatarProperties` (1629) answers.
            // [`State::request_avatar_properties`] posts that call to the frame.
            if let Ok(request) = packet.decode::<AvatarPropertiesRequest>() {
                self.request_avatar_properties(expect, &request)?;
            }
        } else if packet.id == AvatarPropertiesUpdate::ID {
            // `HandlerAvatarPropertiesUpdate` (`LLClientView.cs` 9086-9105):
            // registered async at 8544, so the handler runs on the client's
            // `m_asyncPacketProcess` job queue and the bridge does the same. The
            // handler casts the packet (9091-9092) and copies its seven
            // `PropertiesData` fields into a fresh `UserProfileProperties`
            // (9093-9103) — the three texts through `Utils.BytesToString`, which
            // keeps an embedded NUL and drops one trailing one ([`message_str`])
            // and cuts nothing — and raises `OnUpdateAvatarProperties`, which
            // `UserProfileModule.AvatarPropertiesUpdate` (1759-1786) answers.
            // The packet's own `AgentData.AgentID` is left to the same-agent
            // check above, as for the (169), and its `SessionID` to no one.
            //
            // `request_profile_write` and not a post of its own: the module's
            // handler does work off the frame thread — the service call at
            // 1768-1773 — so this is the (399)'s route and not the (169)'s, and
            // it shares the Q861 four's queue and bound.
            if let Ok(request) = packet.decode::<AvatarPropertiesUpdate>() {
                let properties = &request.properties_data;
                self.request_profile_write(SceneCall::AvatarPropertiesUpdate(
                    SceneAvatarPropertiesUpdate {
                        image_id: properties.image_id,
                        first_life_image_id: properties.fl_image_id,
                        about_text: message_str(&properties.about_text),
                        first_life_text: message_str(&properties.fl_about_text),
                        publish_profile: properties.allow_publish,
                        publish_mature: properties.mature_publish,
                        web_url: message_str(&properties.profile_url),
                    },
                ))?;
            }
        } else if packet.id == EstateOwnerMessage::ID {
            // `HandleEstateOwnerMessage` (LLClientView.cs 11017–11341) reads
            // the method name and switches on it. `setregioninfo` gates on
            // `CanIssueEstateCommand` and converts the nine parameter blocks
            // into the `SetEstateFlagsRequest` arguments; for
            // `estateaccessdelta` (11148–11152, Q617) it gates on the same
            // call and converts the access type and the target user, and for
            // `refreshmapvisibility` (11290–11316, Q740) it reads nothing
            // beyond the name. The decoding runs here, as the pin runs it
            // inside the client stack; the gates run on the region side,
            // where the staff state lives, and a gate failure is silent — no
            // alert, no write — exactly as a post the region refuses. The
            // packet's ids already matched this circuit: `valid_packet_ids`
            // ran first, as the pin's `NeedValidateIDs` check
            // (LLUDPServer.cs 1327–1331) runs it before the handler. A
            // method the pin does not act on, fewer parameter blocks than
            // the case reads, or a conversion that throws posts nothing: the
            // pin's job queue logs the exception and continues (JobEngine.cs
            // 246–250) and the connection lives, and the switch's `default`
            // (11329–11341) logs an unknown method and answers nothing.
            // Ferroan reproduces the answer and not the log: the crate
            // carries no logging facade, and a method the switch does not
            // act on posts nothing here with nothing written. The divergence
            // `docs/found/Q715.md` records, and it has no wire effect on a
            // viewer either way.
            // `setregionterrain` (11095–11125) is Q622 and wants exactly nine
            // blocks; `texturecommit` (11092–11094, Q623) posts
            // the parameterless commit call below, and the access cases and the
            // estate delta's other bits (allow, groups, bans) are later rows.
            // `setregiondebug` (11202–11214, Q741) is the same
            // shape with three parameter blocks and the same gate, and posts
            // nothing on fewer than three.
            //
            // `getinfo` (Q715) is the pin's next case in the same switch
            // (11024–11029): it reads only `MethodData.Invoice`, gates on
            // `CanIssueEstateCommand` and raises `OnDetailedEstateDataRequest`.
            // The cases are told apart by the method name and each returns,
            // so a message carries one and never another; the
            // `setregioninfo` conversion is tried first because it is the
            // narrower test, and a message that is none posts nothing.
            if let Ok(message) = packet.decode::<EstateOwnerMessage>() {
                // The method names are mutually exclusive, so each conversion
                // runs only when the previous one did not match.
                if let Some(write) = crate::estate_owner_message::set_region_info(&message) {
                    self.post_scene(expect.agent_id, SceneCall::SetRegionInfo(write));
                }
                // Q621: the two terrain methods walk every parameter block and
                // fire one event per block (11056–11073 and 11074–11091), so
                // one packet posts one call carrying the converted prefix. A
                // packet with no block that converts posts nothing, as the
                // pin's walk fires no event.
                if let Some(textures) = crate::estate_owner_message::terrain_textures(&message)
                    && !textures.is_empty()
                {
                    self.post_scene(expect.agent_id, SceneCall::SetTerrainTextures(textures));
                }
                if let Some(heights) = crate::estate_owner_message::terrain_heights(&message)
                    && !heights.is_empty()
                {
                    self.post_scene(expect.agent_id, SceneCall::SetTerrainHeights(heights));
                }
                // Q622: `setregionterrain` (11095–11125) reads exactly nine
                // parameter blocks and fires one event with all nine converted
                // arguments, so one packet posts one call or nothing at all —
                // there is no per-block walk and no converted prefix here.
                if let Some(terrain) = crate::estate_owner_message::set_region_terrain(&message) {
                    self.post_scene(expect.agent_id, SceneCall::SetRegionTerrain(terrain));
                }
                // Q623: `texturecommit` (11092–11094) reads nothing beyond the
                // name and carries no estate gate, so any client's commit posts
                // the parameterless call. The pin fires
                // `OnCommitEstateTerrainTextureRequest` into an empty handler
                // (EstateManagementModule.cs 715–718), which the region's arm
                // mirrors: no setting changes and no handshake is resent.
                if crate::estate_owner_message::commit_estate_terrain_texture(&message) {
                    self.post_scene(expect.agent_id, SceneCall::CommitEstateTerrainTexture);
                }
                if let Some(delta) = crate::estate_owner_message::estate_access_delta(&message) {
                    self.post_scene(expect.agent_id, SceneCall::EstateAccessDelta(delta));
                }
                // Q720: `estateexperiencedelta` (11156–11164) is the estate
                // delta case the pin puts next, and reads the same three fields
                // of the same packet under the same outer gate (11157). Its
                // post has the same shape as the one above: the pin raises the
                // delegate directly and it returns void, so the viewer's answer
                // is the `setexperience` packet the region's own worker queues
                // and there is no future for `post_scene` to drop.
                if let Some(delta) = crate::estate_owner_message::estate_experience_delta(&message)
                {
                    // The circuit's own identity rides beside the packet's three
                    // fields, as the pin's request carries its `remote_client`
                    // beside them (1271–1277): the region's dequeue liveness test
                    // and its flush's reply both reach this connection and not
                    // merely this agent, and the generation is what tells this
                    // circuit apart from a replayed admission that kept its
                    // session id.
                    self.post_scene(
                        expect.agent_id,
                        SceneCall::EstateExperienceDelta(
                            delta,
                            ferroan_scene::EstateExperienceCircuit {
                                session: expect.session_id,
                                generation: expect.generation,
                            },
                        ),
                    );
                }
                // Q664: `simulatormessage` (11165–11174) and `instantmessage`
                // (11175–11201) are the two blue-box cases that follow the
                // estate delta cases in the pin's switch, and both gate on the
                // region's `CanIssueEstateCommand` (11166, 11176) — a refusal
                // there is the pin's silent return, no alert and no event.
                // The two posts differ in shape because the region's two arms
                // do: `simulator_blue_box` completes its post before it
                // returns — the frame thread runs the walk, and the answer is
                // `Ready` the moment the call is made, so there is no future
                // for `post_scene` to drop — while `estate_blue_box`'s answer
                // is the raise itself, a future that must run for the
                // delivery and its warn log to happen, so `instantmessage`
                // waits on the circuit's task as the `setregiondebug` case
                // below says of its own.
                if let Some(bluebox) = crate::estate_owner_message::simulator_blue_box(&message) {
                    self.post_scene(expect.agent_id, SceneCall::SimulatorBlueBox(bluebox));
                }
                if let Some(bluebox) =
                    crate::estate_owner_message::estate_blue_box(&message, expect.agent_id)
                {
                    self.forward_estate_blue_box(expect, bluebox).await?;
                }
                // Q739: `terrain`/`bake` (11235-11262) reads the method name
                // and the first parameter block only, and the gate at 11236
                // is the region's, as the other gated cases' are. The pin's
                // handler carries no parameter of the packet onward
                // (`InterfaceBakeTerrain(null)`, TerrainModule.cs 1553), so
                // the post carries nothing. The case's `download filename`
                // arm is Q737's and its `upload filename` arm is Q738's, both
                // just below.
                if crate::estate_owner_message::bake_terrain(&message) {
                    self.post_scene(expect.agent_id, SceneCall::BakeTerrain);
                }
                // Q737: `terrain`/`download filename` (11247-11250) reads the
                // method name, the first parameter block and the viewer's own
                // file name in the second, and the gate at 11236 is the
                // region's as the bake's is. The post carries that file name,
                // which the region echoes back as the download's viewer-side
                // name; the pin's handler returns nothing to the viewer, so
                // this is a post with no answer and the download's alerts and
                // `InitiateDownload` come back on the viewer's feed.
                if let Some(client_filename) =
                    crate::estate_owner_message::request_terrain(&message)
                {
                    self.post_scene(expect.agent_id, SceneCall::RequestTerrain(client_filename));
                }
                // Q738: `terrain`/`upload filename` (11252-11255), the case's
                // third arm and behind the same gate at 11236, reading the
                // method name, the first parameter block and the viewer's own
                // file name in the second. `OnUploadTerrain` is bound to
                // `HandleUploadTerrain` (`EstateManagementModule.cs` 2353),
                // which returns nothing to its caller, so this is a post with no
                // answer and the upload's `RequestXfer` and alerts come back on
                // the viewer's feed. The three arms of the case are mutually
                // exclusive and each `break`s, so a packet posts at most one of
                // the three.
                if let Some(client_filename) = crate::estate_owner_message::upload_terrain(&message)
                {
                    self.post_scene(expect.agent_id, SceneCall::UploadTerrain(client_filename));
                }
                // Q716: `estatechangeinfo` (11264–11271) is the pin's next
                // gated estate write in the same switch, and the only one that
                // converts with `Convert.ToUInt32`. It reads
                // `MethodData.Invoice` and the two parameter words of
                // 11267–11268 and raises `OnEstateChangeInfo`, which
                // `EstateManagementModule` subscribes at 2343. The gate at
                // 11265 is the region's, as the other cases' are. A packet
                // with fewer than three parameter blocks, or a word that will
                // not convert, posts nothing: the pin's
                // `IndexOutOfRangeException` or `FormatException`/
                // `OverflowException` escapes to the job queue, which logs and
                // continues (JobEngine.cs 218–252), and the write does not
                // happen. The names are mutually exclusive and each case
                // returns, so this is a fourth recognizer and not a fourth
                // link in the chain below.
                if let Some(change) = crate::estate_owner_message::estate_change_info(&message) {
                    self.post_scene(expect.agent_id, SceneCall::EstateChangeInfo(change));
                }
                // Q743: `telehub` (11273-11288) is the pin's next gated estate
                // write in the same switch. It reads `ParamList[0]` as the
                // command word and, for every command but `info ui`,
                // `ParamList[1]` through `Convert.ToUInt32` inside a
                // `try`/`catch` that leaves `param1` at zero when the word is
                // missing or will not convert, and raises
                // `OnEstateManageTelehub`. The gate at 11274 is the region's,
                // as the other cases' are. A packet with no parameter block at
                // all throws `IndexOutOfRangeException` on `ParamList[0]`
                // outside that `catch`, into the job queue, which logs and
                // continues (JobEngine.cs 218-252) and raises nothing; the
                // recognizer answers `None` for it. The names are mutually
                // exclusive and each case returns, so this is a recognizer of
                // its own and not a link in the chain below.
                if let Some(command) = crate::estate_owner_message::telehub(&message) {
                    self.post_scene(expect.agent_id, SceneCall::Telehub(command));
                }
                if crate::estate_owner_message::refresh_map_visibility(&message) {
                    self.post_scene(expect.agent_id, SceneCall::RefreshMapVisibility);
                } else if let Some(debug) = crate::estate_owner_message::set_region_debug(&message)
                {
                    // The frame owns the three flags, so this waits for it, as
                    // the parcel and object forwards above do. `post_scene`
                    // would drop the answer's future before it ran.
                    self.forward_region_debug(expect, debug).await?;
                } else if let Some(invoice) =
                    crate::estate_owner_message::estate_info_invoice(&message)
                {
                    self.post_scene(expect.agent_id, SceneCall::EstateInfoRequest { invoice });
                }
                // Q724: `estatechangecovenantid` (11137–11146) walks every
                // parameter block and fires one event per block, so one packet
                // posts one call carrying the converted prefix. A packet with no
                // block that converts posts nothing, as the pin's walk fires no
                // event. The gate (11138) is the region's, as the other three's
                // are.
                if let Some(ids) = crate::estate_owner_message::estate_covenant_change(&message)
                    && !ids.is_empty()
                {
                    self.post_scene(expect.agent_id, SceneCall::ChangeEstateCovenant(ids));
                }
                // Q726: `restart` (11126–11136) walks every parameter block and
                // converts each through `Utils.TryParseSingle`, firing
                // `OnEstateRestartSimRequest` with the pin's `(int)timeSeconds`
                // per converting block; the gate at 11127 is the region's, as the
                // other cases' are, and it runs even when no block converts. One
                // packet posts one call carrying every converted delay, and a
                // packet whose blocks none convert posts the call with an empty
                // vec, as the pin's `foreach` fires no event.
                if let Some(seconds) = crate::estate_owner_message::restart(&message) {
                    self.post_scene(expect.agent_id, SceneCall::EstateRestart(seconds));
                }
                // Q726: `teleporthomeuser` (11216–11222) reads `ParamList[1]`
                // through `UUID.TryParse` and fires
                // `OnEstateTeleportOneUserHomeRequest` with `kick: false`; the
                // gate at 11217 is the region's. The delivery is awaited on the
                // circuit's task, as `estate_blue_box`'s is, because the region's
                // arm runs the `EstateModule` override and `post_scene` would
                // drop the answer's future before it ran.
                if let Some(prey) = crate::estate_owner_message::teleport_home_user(&message) {
                    self.forward_estate_home_one(expect, prey, false).await?;
                }
                // Q726: `teleporthomeallusers` (11223–11228) reads no parameter
                // block and fires `OnEstateTeleportAllUsersHomeRequest`; the gate
                // at 11224 is the region's. Awaited, as `teleporthomeuser`'s is.
                if crate::estate_owner_message::teleport_home_all_users(&message) {
                    self.forward_estate_home_all(expect).await?;
                }
                // Q726: `kickestate` (11319–11327) reads `ParamList[0]` — the
                // first block, where `teleporthomeuser` reads the second — through
                // `UUID.TryParse` and fires the same
                // `OnEstateTeleportOneUserHomeRequest` with `kick: true`; the gate
                // at 11321 is the region's. Awaited, as the home's is.
                if let Some(prey) = crate::estate_owner_message::kick_estate(&message) {
                    self.forward_estate_home_one(expect, prey, true).await?;
                }
            }
        } else if packet.id == EstateCovenantRequest::ID {
            // `HandleEstateCovenantRequest`
            // (LLClientView.cs 11358–11362) casts the packet and reads nothing
            // of it: the (203) request carries the circuit's own ids, which
            // `valid_packet_ids` already matched, and the reply is the region's
            // to build (Q724). No gate runs here or anywhere before the frame:
            // the pin's case checks no permission, so any client that reaches
            // this branch posts the request.
            self.post_scene(expect.agent_id, SceneCall::EstateCovenantRequest);
        } else if packet.id == RequestRegionInfo::ID {
            // `HandleRequestRegionInfo` (`LLClientView.cs` 11352-11356) casts
            // the packet to reach `AgentData` and then invokes
            // `OnRegionInfoRequest` with the client alone: the block is read
            // and discarded, and no field of it reaches the region. The decode
            // here is that cast — a body that does not decode posts nothing,
            // as a packet the pin could not deserialize never reaches its
            // handler. The ids were already checked: the template gives this
            // message both of them, so `valid_packet_ids` above dropped a
            // mismatched packet before this arm, and the handler reads no
            // permission of its own (8527 registers it for every UDP client).
            if packet.decode::<RequestRegionInfo>().is_ok() {
                self.post_scene(expect.agent_id, SceneCall::RequestRegionInfo);
            }
        } else if packet.id == RequestGodlikePowers::ID {
            // `HandleRequestGodlikePowers` (`LLClientView.cs`
            // 11368-11378) casts the packet, checks both of its ids and invokes
            // `OnRequestGodlikePowers` with the agent, the session, the token
            // and the `Godlike` flag. The ids were already checked: the
            // template gives this message both of them at the two offsets it
            // marks, so `valid_packet_ids` above dropped a mismatched packet
            // before this arm, and that gate is the pin's own `NeedValidateIDs`
            // check. `GodsModule.RequestGodlikePowers` (157-171) reads the flag
            // and drops the token, and 164-165's second session comparison has
            // no counterpart here (`docs/found/Q858.md`). The decode is the
            // cast: a body that does not decode posts nothing, as a packet the
            // pin could not deserialize never reaches its handler.
            if let Ok(request) = packet.decode::<RequestGodlikePowers>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::RequestGodlikePowers {
                        godlike: request.request_block.godlike,
                    },
                );
            }
        } else if packet.id == UseCircuitCode::ID {
            if let Ok(code) = packet.decode::<UseCircuitCode>()
                && code.circuit_code.code == expect.circuit_code
                && same_agent(code.circuit_code.id, code.circuit_code.session_id, expect)
            {
                self.seat_bake(expect);
            }
        } else if packet.id == LogoutRequest::ID {
            let mut reply = LogoutReply::default();
            reply.agent_data.agent_id = expect.agent_id;
            reply.agent_data.session_id = expect.session_id;
            reply.inventory_data.push(logout_reply::InventoryData {
                item_id: Uuid::nil(),
            });
            self.send_message(sock, from, &reply, true).await?;
            // LogoutHandler sends a reliable reply then CloseWithoutChecks
            // closes without waiting for an acknowledgement.
            return Ok(true);
        } else if packet.id == RequestXfer::ID {
            // HandleRequestXfer (LLClientView.cs 10348-10352) reads the id
            // and the name through Util.FieldToString, and nothing else: the
            // path, the delete flag and the VFile fields belong to the
            // upload direction. The template marks the message NotTrusted and
            // it carries no AgentData, so no id check ran above and none runs
            // here, as in the pin. The burst's two readings are this
            // circuit's at arrival — the task bucket's requested drip
            // (GetThrottleSetting(4), LLUDPClient.cs 771-777) and the ping
            // the EMA tracks — because the frame thread cannot read them
            // (XferModule.cs 269-270).
            if let Ok(request) = packet.decode::<RequestXfer>() {
                let task_throttle = self
                    .throttle
                    .requested_drips()
                    .map_or(0, |drips| drips[TASK] as i64);
                self.post_scene(
                    expect.agent_id,
                    SceneCall::XferRequest {
                        xfer_id: request.xfer_id.id,
                        file_name: ferroan_protocol::field_to_string(&request.xfer_id.filename),
                        task_throttle,
                        ping_ms: i64::from(self.ping_ms),
                    },
                );
            }
        } else if packet.id == SendXferPacket::ID {
            // HandleSendXferPacket (LLClientView.cs 10354-10358) reads the id,
            // the packet number with its last-packet bit still on and
            // DataPacket.Data, and raises OnXferReceive. The pin queues this one
            // beside RequestXfer and AbortXfer on its async packet processor
            // (8590-8592), as the comment on the AbortXfer arm below records.
            // The route is the region's to make: the upload machine's id is the
            // one the region began, and a packet that is not it answers nothing
            // (EstateTerrainXferHandler.cs 89-90), exactly as the pin's
            // subscription does when no upload is being taken. The template marks
            // the message NotTrusted and carries no AgentData, so no id check ran
            // above; `expect.agent_id` rides the post, answered only for its viewer.
            if let Ok(received) = packet.decode::<SendXferPacket>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::XferUploadPacket {
                        xfer_id: received.xfer_id.id,
                        packet: received.xfer_id.packet,
                        data: received.data_packet.data,
                    },
                );
            }
        } else if packet.id == ConfirmXferPacket::ID {
            // HandleConfirmXferPacket (10360-10364) reads the id and the
            // packet number with its high bit still on; the module masks it
            // (XferModule.cs 441).
            if let Ok(confirm) = packet.decode::<ConfirmXferPacket>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::XferConfirm {
                        xfer_id: confirm.xfer_id.id,
                        packet: confirm.xfer_id.packet,
                    },
                );
            }
        } else if packet.id == AbortXfer::ID {
            // HandleAbortXfer (10366-10370) reads the id. The pin queues this
            // one and RequestXfer on its async packet processor (8590-8592)
            // and runs ConfirmXferPacket on the packet thread (8521); every
            // post here rides to the frame thread the same way, so the
            // distinction carries nothing observable.
            if let Ok(abort) = packet.decode::<AbortXfer>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::XferAbort {
                        xfer_id: abort.xfer_id.id,
                    },
                );
            }
        } else if packet.id == RequestTaskInventory::ID {
            // `HandleRequestTaskInventory` (`LLClientView.cs` 10592-10596) casts
            // the packet to reach `AgentData` and then invokes
            // `OnRequestTaskInventory` with the client and
            // `requesttask.InventoryData.LocalID`: the block is read for its one
            // field and nothing else reaches the region. The decode here is that
            // cast — a body that does not decode posts nothing, as a packet the
            // pin could not deserialize never reaches its handler. The ids were
            // already checked: the template gives this message both of them and
            // the pin registers it with id validation (8610), so
            // `valid_packet_ids` above dropped a mismatched packet. The handler
            // runs no permission of its own; the region's inventory-edit check
            // sets the two figures the file's asset ids and its privileged mask
            // are built from, and it runs on the frame.
            if let Ok(request) = packet.decode::<RequestTaskInventory>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::RequestTaskInventory {
                        local_id: request.inventory_data.local_id,
                    },
                );
            }
        } else if packet.id == MoveTaskInventory::ID {
            // `HandleMoveTaskInventory` (`LLClientView.cs` 10643-10650) casts
            // the packet to reach both blocks and invokes `OnMoveTaskItem` with
            // the client and three fields: `AgentData.FolderID` (10647),
            // `InventoryData.LocalID` (10648) and `InventoryData.ItemID`
            // (10649). The decode here is that cast — a body that does not
            // decode posts nothing, as a packet the pin could not deserialize
            // never reaches its handler. The ids were already checked: the
            // template gives this message `AgentData` and the pin registers it
            // with id validation (8613), so `valid_packet_ids` above dropped a
            // mismatched packet. `Scene.cs` 3689 wires the event to
            // `Scene.ClientMoveTaskInventoryItem` (`Scene.Inventory.cs`
            // 2082-2114), which resolves the prim, finds the row, puts
            // `CanCopyObjectInventory` (2273-2309) over it and builds the copy
            // — all of it store reads, all of it on the frame thread — and the
            // one service call rides the region's inventory worker, which posts
            // the `UpdateCreateInventoryItem` the pin's 714 owes and the
            // completion 2069's prim-side removal rides.
            if let Ok(move_task) = packet.decode::<MoveTaskInventory>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::MoveTaskInventory {
                        local_id: move_task.inventory_data.local_id,
                        item_id: move_task.inventory_data.item_id,
                        folder_id: move_task.agent_data.folder_id,
                        // This circuit's own admission generation, stamped where
                        // the packet is handled and not where it is read: the
                        // pin queues the handler on this client's `JobEngine`
                        // (`LLClientView.cs` 786) and the frame must be able to
                        // tell this circuit's drag from a replacement's.
                        generation: expect.generation,
                    },
                );
            }
        } else if packet.id == TransferRequest::ID {
            // `HandleTransferRequest` (`LLClientView.cs` 10192-10221 at Pin10),
            // registered at 8520. It reads `TransferInfo.SourceType` and
            // branches on the three sources it names, and `MakeAssetRequest`
            // (13295-13301) picks the asset id out of `Params` by that source —
            // so the four fields the packet carries are all that reaches the
            // region and the three ids come out of `params` on the frame thread,
            // at the offsets 10225-10227 names. The packet carries no
            // `AgentData`, so `valid_packet_ids` above has nothing to check and
            // `expect.agent_id` is the only identity; every refusal in
            // `HandleSimInventoryTransferRequestWithPermsCheck` (10223-10332) is
            // a bare `return` and the packet is never answered.
            if let Ok(request) = packet.decode::<TransferRequest>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::TransferRequest {
                        transfer_id: request.transfer_info.transfer_id,
                        channel_type: request.transfer_info.channel_type,
                        source_type: request.transfer_info.source_type,
                        params: request.transfer_info.params,
                    },
                );
            }
        } else if packet.id == TransferAbort::ID {
            // `HandleTransferAbort` (`LLClientView.cs` 11586-11588 at Pin10),
            // registered at 8530, and **empty**. `SendTransferAbort`
            // (3318-3325) — the one method that builds a `TransferAbortPacket` —
            // has no caller anywhere in the tree, a missing asset going through
            // `SendAssetNotFound` (3810-3821) instead. The post exists so the
            // packet is recognised rather than falling out of this chain, and
            // the frame's apply arm sends nothing, logs nothing and changes
            // nothing, which is what the pin does. As with 153 above the packet
            // carries no `AgentData`.
            if let Ok(abort) = packet.decode::<TransferAbort>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::TransferAbort {
                        transfer_id: abort.transfer_info.transfer_id,
                        channel_type: abort.transfer_info.channel_type,
                    },
                );
            }
        } else if packet.id == RezScript::ID {
            // `HandleRezScript` (`LLClientView.cs` 10652-10686) casts the packet,
            // compares `AgentData.SessionID` and `AgentData.AgentID` with its own
            // client (10659) and then copies nineteen fields of `InventoryBlock`
            // onto an `InventoryItemBase` (10662-10683). The two ids were already
            // compared: the template gives this message both of them and the pin
            // registers it with id validation (8615), so `valid_packet_ids` above
            // dropped a mismatched packet and 10659 has nothing left to do here.
            // The pin's cross-naming carries: `CurrentPermissions` reads
            // `OwnerMask` and `EveryOnePermissions` reads `EveryoneMask`
            // (10669-10670), and `CreatorID` goes out as a string at 10666 and
            // comes back as a uuid through `CreatorIdAsUuid`, which `RezNewScript`
            // reads at 2717, so the block's own uuid crosses unchanged. `Type` and
            // `InvType` are the block's two signed bytes and stay `sbyte` through
            // the pin's `AssetType` cast at 2697. The two variable fields go
            // through `Util.FieldToString` as 10680-10681 do. One post, no answer:
            // the handler's `OnRezScript` is the region's, and `Scene.RezScript`
            // returns void.
            if let Ok(rez) = packet.decode::<RezScript>() {
                let block = &rez.inventory_block;
                self.post_scene(
                    expect.agent_id,
                    SceneCall::RezScript(ferroan_scene::rez_script::RezScriptJob {
                        agent: expect.agent_id,
                        item_id: block.item_id,
                        part: block.folder_id,
                        name: field_to_string(&block.name),
                        description: field_to_string(&block.description),
                        inv_type: i32::from(block.inv_type),
                        asset_type: i32::from(block.type_),
                        owner: block.owner_id,
                        creator: block.creator_id,
                        group: block.group_id,
                        base_permissions: block.base_mask,
                        current_permissions: block.owner_mask,
                        everyone_permissions: block.everyone_mask,
                        next_permissions: block.next_owner_mask,
                        flags: block.flags,
                        creation_date: block.creation_date as u32,
                    }),
                );
            }
        } else if packet.id == RemoveTaskInventory::ID {
            // `HandleRemoveTaskInventory` (`LLClientView.cs` 10637-10641) casts
            // the packet to reach `InventoryData` and invokes
            // `OnRemoveTaskItem` with the client and two fields:
            // `InventoryData.ItemID` (10639) and `InventoryData.LocalID`
            // (10640). This is the one handler of the four task-inventory
            // packets that reads no field of `AgentData`, and the only one with
            // no null-event guard: 10639 invokes the delegate whether or not
            // anything subscribed it, so a region that never wired
            // `OnRemoveTaskItem` runs the handler and hears nothing, where 286's
            // handler answers at its first line. The decode here is that cast —
            // a body that does not decode posts nothing, as a packet the pin
            // could not deserialize never reaches its handler. The ids were
            // already checked: the template gives this message `AgentData` and
            // the pin registers it with id validation (8612), so
            // `valid_packet_ids` above dropped a mismatched packet.
            // `Scene.cs` 3687 wires the event to `Scene.RemoveTaskInventory`
            // (`Scene.Inventory.cs` 1899-1944), which resolves the prim, gates
            // it, finds the row and reads the Trash folder — all store reads, on
            // the frame thread — and the one service call rides the region's
            // inventory worker beside 288's.
            if let Ok(remove_task) = packet.decode::<RemoveTaskInventory>() {
                self.post_scene(
                    expect.agent_id,
                    SceneCall::RemoveTaskInventory {
                        local_id: remove_task.inventory_data.local_id,
                        item_id: remove_task.inventory_data.item_id,
                        // This circuit's own admission generation, stamped where
                        // the packet is handled and not where it is read, as
                        // 288's is: the pin queues this handler on this client's
                        // `JobEngine` (`LLClientView.cs` 8612) and the frame must
                        // be able to tell this circuit's delete from a
                        // replacement's.
                        generation: expect.generation,
                    },
                );
            }
        } else if packet.id == ForceScriptControlRelease::ID {
            // `HandleForceScriptControlRelease` (`LLClientView.cs` 9614-9617)
            // takes the packet as `_`: it reads no field of it and invokes
            // `OnForceReleaseControls` with the client and the client's own
            // `m_agentId`, whose one subscriber is the agent's own
            // `ScenePresence` (1372). The decode here is the pin's cast
            // discipline and nothing more — a body that does not decode posts
            // nothing, as a packet the pin could not deserialize never reaches
            // its handler. The ids were already checked: the template gives this
            // message both of them and the pin registers it with id validation
            // (8572), so `valid_packet_ids` above dropped a mismatched packet.
            //
            // The table's second argument is `Async` (13416), not id validation,
            // and so puts the handler on `m_asyncPacketProcess` (776-800)
            // instead of the circuit's task; the post rides to the frame thread
            // either way, and as with `AbortXfer` above the distinction carries
            // nothing observable.
            if let Ok(_release) = packet.decode::<ForceScriptControlRelease>() {
                self.post_scene(expect.agent_id, SceneCall::ForceScriptControlRelease);
            }
        }
        Ok(false)
    }
    async fn send_arrival(
        &mut self,
        sock: &impl DatagramIo,
        to: SocketAddr,
        expect: &CircuitExpect,
    ) -> Result<(), CircuitError> {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as u32;
        let mut reply = self.arrival.build(expect, timestamp);
        let avatar = self.arrival.avatar.clone();
        let region_handle = self.arrival.region_handle;
        let position = self.login_position(expect.agent_id).await?;
        // `ScenePresence.cs` 1253 runs `ControllingClient.RefreshGroupMembership`
        // at the tail of the presence constructor, so the session's cached active
        // group is resolved before the viewer can ask the `GroupMemberData` cap
        // anything, and the cap's zero-id fallback at `BunchOfCaps.cs`
        // 2208–2213 reads that group instead of the zero the fresh presence
        // holds. `login_position` above has already awaited the `Arrive` that
        // builds it, so this lands after it on the same inbound queue. Zero posts
        // nothing: the presence already holds zero, and a zero post could land
        // after a crossing's restore (`SceneCall::Complete`) and take a group the
        // agent holds — the pin writes its zero at 13232–13237 only where the
        // constructor runs first and no restore follows (Q762).
        //
        // A presence whose group is already resolved posts nothing either, and
        // for the same reason one step further on. The initialize belongs to the
        // presence's creation and runs once there: `ScenePresence.cs` 1253 in the
        // constructor, then `CopyFrom`'s transferred group at 5466-5472 after it,
        // the later of the two winning. [`Self::active_group_resolved`] records
        // that one of the two has landed on the presence this circuit seated —
        // [`Self::finish_return`] sets it for a crossing that carried a group,
        // and this post sets it for the initialize itself — so re-posting the
        // group this circuit sampled when it opened would overwrite the
        // transferred group with a stale one and leave the cap's zero-id fallback
        // (`BunchOfCaps.cs` 2210) answering a member list from it (Q762). A
        // circuit whose crossing carried no group still owes the initialize,
        // because the pin's gate at 5462 then never runs and the constructor's
        // word is all the presence has. An arrival after an earlier one on the
        // same circuit owes none, which is why the flag is not cleared here: a
        // teleport runs neither write again, `DoTeleportInternal` copying with
        // `isCrossUpdate` false at `EntityTransferModule.cs` 1168 and 1397 so
        // that 5289 fills no title and 5462 never runs, and the presence the
        // frame's `or_insert_with` already made keeps the word it holds.
        let active_group = self.arrival.active_group;
        if active_group != Uuid::nil() && !self.active_group_resolved {
            self.active_group_resolved = true;
            self.forward_active_group(expect.agent_id, active_group);
        }
        let look_at = self.arrival.look_at;
        reply.data.position = position.into();
        self.send_message(sock, to, &reply, true).await?;
        // `MoveAgentIntoRegion` has gone out. `sendClientInitialLandInfo`
        // queues the parcel element next (`ScenePresence.cs` 2441, then 2475).
        // A refused post does not stop the rest of this arrival.
        if let Some(scene) = self.login_scene.clone() {
            let _ = scene(expect.agent_id, SceneCall::InitialLand).reply().await;
        }
        // CompleteMovement queues the avatar full update, then appearance, on
        // the task category (`SendEntityFullUpdateImmediate`, `SendAppearance`).
        // Land stays queued until its bucket and the reliable window have room.
        if let Some(avatar) = avatar {
            let time_dilation = self
                .feed
                .as_ref()
                .map(|feed| feed.updates.time_dilation())
                .unwrap_or(1.0);
            let update = avatar.object_update(region_handle, position, look_at, time_dilation);
            self.enqueue_task(&update)?;
            let appearance = avatar.appearance();
            self.enqueue_task(&appearance)?;
        }
        // CompleteMovement queues terrain and the overlay unless a crossing
        // update remains. Positive teleport flags already cleared that state.
        if land_at_complete(self.arrival.teleport_flags, self.arrival.crossing_flags) {
            self.enqueue_staged_land();
        }
        Ok(())
    }

    /// Use the pose the frame already stored. The first arrival posts the login
    /// pose and holds the actor. This sample releases it. A tick before the
    /// sample would move the position this packet and GridUser still report.
    /// A hop completion holds the actor the same way until this sample. A
    /// later arrival, after a teleport or a hop, resets the command and the
    /// physics velocity to rest and keeps the stored position.
    async fn login_position(&self, agent: Uuid) -> Result<[f32; 3], CircuitError> {
        let Some(scene) = self.login_scene.clone() else {
            return Ok(self.arrival.position);
        };
        let pose = LoginPose {
            position: self.arrival.position,
            rotation: LOGIN_ROTATION,
            velocity: [0.0, 0.0, 0.0],
            control_flags: 0,
            draw_distance: LOGIN_DRAW_DISTANCE,
        };
        let look_at = self.arrival.look_at;
        match scene(agent, SceneCall::Arrive(pose, look_at)).reply().await {
            Ok(SceneReply::Pose(stored)) => Ok(stored.position),
            _ => Err(CircuitError::SceneInbound),
        }
    }

    /// Forward one same-region teleport. The frame owns the landing. No scene,
    /// or a full inbound queue, fails the teleport before its packets.
    async fn teleport_scene(
        &self,
        agent: Uuid,
        region: &crate::teleport::TeleportRegion,
        position: [f32; 3],
        look_at: [f32; 3],
        flags: u32,
    ) -> Result<SceneMove, CircuitError> {
        let Some(scene) = self.login_scene.clone() else {
            return Err(CircuitError::SceneInbound);
        };
        let answer = scene(
            agent,
            SceneCall::Teleport(TeleportRequest {
                position,
                look_at,
                half_height: region.half_height,
                default_landing: region.default_landing,
                size_x: region.size_x,
                size_y: region.size_y,
                flags,
            }),
        );
        match answer.reply().await {
            Ok(SceneReply::Moved(moved)) => Ok(moved),
            _ => Err(CircuitError::SceneInbound),
        }
    }

    /// Forward a hop completion. No scene is not an error. A full queue is
    /// ignored by the caller: the return packets still go out.
    async fn complete_scene(
        &self,
        agent: Uuid,
        pose: crate::return_hop::ReturnPose,
    ) -> Result<[f32; 3], CircuitError> {
        let Some(scene) = self.login_scene.clone() else {
            return Ok(pose.position);
        };
        match scene(agent, SceneCall::Complete(pose)).reply().await {
            Ok(SceneReply::Pose(stored)) => Ok(stored.position),
            _ => Err(CircuitError::SceneInbound),
        }
    }

    /// `AgentUpdate` onto the frame, without waiting. A missing scene leaves
    /// the circuit up. A refused post waits here, the latest only. An update
    /// that arrives while the avatar is on its way to another region is dropped
    /// here and never held (Q511c).
    ///
    /// The pin takes that drop off the presence at the moment it handles the
    /// update: `LLClientView.HandleAgentUpdate` returns on
    /// `SceneAgent.IsInTransit` (`LLClientView.cs` 8833-8845 at Pin10
    /// `7dbaf74dd6`), so a packet inside the transfer window is never handled and
    /// the movement waits for the next update the viewer sends after the crossing.
    /// Holding it instead and posting it when the transfer settles lands it
    /// *behind* the crossing it arrived during — the word the frame's guard reads
    /// is the circuit's at post time, the settle has cleared it, and the movement
    /// takes effect after a transfer that may have failed: the pin's own failure
    /// exit sends `SendTeleportFailed` and clears `IsInTransit` on the next line
    /// (`EntityTransferModule.cs` 1102-1103), so a held update posts behind both.
    ///
    /// The drop is silent and not a refusal the viewer is told about, as the
    /// pin's is, and it costs nothing else: no hold, no post, and no sequence
    /// number spent, `Body::apply`'s filter keeping the last sequence it handled
    /// so the next update still carries the movement. The region's own raise and
    /// its clear are separate notifications and are posted whatever this does
    /// ([`Self::forward_transit`]).
    fn forward_agent_update(
        &mut self,
        expect: &CircuitExpect,
        sequence: u32,
        message: &AgentUpdate,
    ) {
        if self.login_scene.is_none() {
            return;
        }
        if self.in_transit {
            // Dropped at receipt, the pin's own moment and not at post time. The
            // stamp below can therefore only answer false, and the word the
            // frame's guard reads is re-sampled where the post happens, for an
            // update this hold keeps across a hop (`Self::flush_motion`).
            return;
        }
        let child = self
            .return_slot
            .as_ref()
            .is_some_and(|slot| slot.is_child());
        let update = AgentMotionUpdate {
            received: std::time::Instant::now(),
            sequence,
            child,
            in_transit: self.in_transit,
            body_rotation: message.agent_data.body_rotation.to_array(),
            head_rotation: message.agent_data.head_rotation.to_array(),
            state: message.agent_data.state,
            camera_center: message.agent_data.camera_center.to_array(),
            camera_at: message.agent_data.camera_at_axis.to_array(),
            camera_left: message.agent_data.camera_left_axis.to_array(),
            camera_up: message.agent_data.camera_up_axis.to_array(),
            far: message.agent_data.far,
            control_flags: message.agent_data.control_flags,
            flags: message.agent_data.flags,
        };
        self.pending_update = Some((expect.agent_id, update));
        self.flush_motion();
    }

    /// `HandleAgentAnimation` onto the frame, without waiting. The frame
    /// refuses a child. The ids were checked with the packet. A full inbound
    /// queue keeps the post; C# runs this handler on `packetInbox` and does
    /// not drop it (`LLClientView.cs` `HandleAgentAnimation`).
    fn forward_agent_animation(&mut self, expect: &CircuitExpect, message: &AgentAnimation) {
        if self.login_scene.is_none() {
            return;
        }
        let changes = message
            .animation_list
            .iter()
            .map(|block| (block.anim_id, block.start_anim))
            .collect();
        self.enqueue_animation(expect.agent_id, changes);
        self.flush_animations();
    }

    /// Keep one refused animation post. The next one past
    /// [`INBOUND_RETRY_CAP`] is dropped and reports `region.inbound-retry`.
    fn enqueue_animation(&mut self, agent: Uuid, changes: Vec<(Uuid, bool)>) {
        if self.pending_animations.len() >= INBOUND_RETRY_CAP {
            ferroan_diag::refuse(
                REGION_INBOUND_RETRY,
                Kind::Hard,
                INBOUND_RETRY_CAP as u64,
                (self.pending_animations.len() + 1) as u64,
                "inbound-retry",
            );
            return;
        }
        self.pending_animations.push_back((agent, changes));
    }

    /// Post the oldest waiting `AgentAnimation`, then the next, and stop at
    /// the first the frame still refuses. A newer post never passes an older
    /// one.
    fn flush_animations(&mut self) {
        let Some(scene) = self.login_scene.clone() else {
            return;
        };
        while let Some((agent, changes)) = self.pending_animations.front().cloned() {
            if scene(agent, SceneCall::AgentAnimation(changes)).refused() {
                return;
            }
            self.pending_animations.pop_front();
        }
    }

    /// `SetAlwaysRun` onto the frame, without waiting. Only the latest value
    /// matters, so a refused post replaces any older one still waiting.
    fn forward_always_run(&mut self, expect: &CircuitExpect, always_run: bool) {
        if self.login_scene.is_none() {
            return;
        }
        self.always_run = Some((expect.agent_id, always_run));
        self.flush_motion();
    }

    /// The region's own crossing state onto the frame, without waiting and
    /// without a viewer packet (Q511c). The pin raises `IsInTransit` inside
    /// `EntityTransferModule.DoTeleportInternal` and clears it at every exit of
    /// that transfer, and neither is something the viewer sends, so the frame
    /// cannot wait for its next movement update to hear it. Only the latest
    /// value matters, so a refused post replaces any older one waiting.
    ///
    /// `local_transit` rides the same post because the pin writes the two words
    /// at the same statement (`EntityTransferModule.cs` 1006-1007) and the
    /// `GroupMemberData` cap reads them together (Q762). The settle passes the
    /// circuit's held word back rather than a fresh one: the pin's settle paths
    /// write `IsInTransit = false` and leave `IsInLocalTransit` where the raise
    /// put it.
    fn forward_transit(&mut self, agent: Uuid, transit: bool, local_transit: bool) {
        if self.login_scene.is_none() {
            return;
        }
        self.pending_transit = Some((agent, transit, local_transit));
        self.flush_motion();
    }

    /// The session's active-group cache write onto the frame, without waiting and
    /// without a viewer packet (Q762). [`Self::send_agent_data_update`] holds it
    /// beside the (387) it travels with, because the pin writes
    /// `m_activeGroupID` *before* it builds that packet
    /// (`LLClientView.cs` 3164-3168) and a post the frame refuses must not leave
    /// the viewer holding a group the cap's zero-id fallback at
    /// `BunchOfCaps.cs` 2210 never reads back. Only the latest value matters, so
    /// a refused post replaces any older one waiting, as with
    /// [`Self::forward_transit`]; the packet itself is queued whatever this does,
    /// because the pin's `OutPacket` at 3179 is unconditional and a held group
    /// would hold the viewer's panel with it.
    fn forward_active_group(&mut self, agent: Uuid, group: Uuid) {
        if self.login_scene.is_none() {
            return;
        }
        self.pending_active_group = Some((agent, group));
        self.flush_motion();
    }

    /// A property, select, or delete post. A full inbound queue drops it.
    fn post_scene(&mut self, agent: Uuid, call: SceneCall) {
        if let Some(scene) = self.login_scene.clone() {
            let _ = scene(agent, call);
        }
    }

    /// `RegionHandshakeReply` onto the frame, without waiting.
    fn forward_handshake_reply(&mut self, expect: &CircuitExpect, flags: u32) {
        if self.login_scene.is_none() {
            return;
        }
        self.handshake_reply = Some((expect.agent_id, flags));
        self.flush_motion();
    }

    /// Post waiting `AgentAnimation` posts oldest first, then the waiting
    /// `RegionHandshakeReply`, the waiting `AgentSetAppearance`, the waiting
    /// `AgentIsNowWearing`, the waiting `SetAlwaysRun`, the waiting
    /// `AgentUpdate`, the waiting active-group cache write, and last the waiting
    /// crossing state. The update stays while the always-run is still refused, so
    /// it never applies with the old speed. An animation post does not wait
    /// behind that always-run: a stop has to land. Neither does the appearance,
    /// which goes before it, nor the crossing state, which goes after the update.
    /// The region's word is not a viewer's and must not wait on a packet, and an
    /// update carrying a stale word must not land after the transition that
    /// supersedes it, so the two ends of the order are the two that matter
    /// (Q511c).
    ///
    /// The active-group write sits between the update and the crossing state
    /// because it is the (386)/(387)'s own companion and not the region's word:
    /// the pin writes it inside `SendAgentDataUpdate` (3166-3168) and the crossing
    /// raise inside `DoTeleportInternal` (1006-1007), and neither order is the
    /// pin's to give. It is retried here rather than dropped, so a full frame
    /// queue delays the cache and cannot split it from the packet the viewer
    /// already holds (Q762).
    fn flush_motion(&mut self) {
        self.flush_animations();
        let Some(scene) = self.login_scene.clone() else {
            return;
        };
        if let Some((agent, flags)) = self.handshake_reply
            && !scene(agent, SceneCall::HandshakeReply(flags)).refused()
        {
            self.handshake_reply = None;
        }
        // `SetAppearanceInput` is not `Copy`, unlike the two posts above, and a
        // refused post has to keep the latest, so the attempt posts a clone and
        // the field is cleared only once the frame took it. The clone is bounded
        // by the datagram the packet arrived in.
        if let Some((agent, input)) = self.pending_set_appearance.clone()
            && !scene(agent, SceneCall::SetAppearance(input)).refused()
        {
            self.pending_set_appearance = None;
        }
        // Q917: the outfit post goes behind the bake post and ahead of the
        // always-run, on the same reasoning — a viewer sends the two packets
        // together, the frame holds the look and the outfit in separate places,
        // and the deferred save reads both when it fires, so neither order can
        // lose a change. The rows are not `Copy`, so this clones for the same
        // reason the post above does.
        if let Some((agent, rows)) = self.pending_now_wearing.clone()
            && !scene(agent, SceneCall::NowWearing(rows)).refused()
        {
            self.pending_now_wearing = None;
        }
        let mut always_run_held = false;
        if let Some((agent, always_run)) = self.always_run {
            if scene(agent, SceneCall::AlwaysRun(always_run)).refused() {
                always_run_held = true;
            } else {
                self.always_run = None;
            }
        }
        if !always_run_held && let Some((agent, mut update)) = self.pending_update {
            // The crossing word is read here and not when the packet arrived. The
            // packet that arrived *inside* the transfer window never reached this
            // hold — `forward_agent_update` drops it where the pin drops it, at
            // receipt — so what stands here was received before the hop and the
            // hop started while the hold was on. A word sampled at receipt would
            // then be the one from before the hop, and the frame writes that word
            // onto the presence on every update, so it would clear the flag the
            // region had just raised. The pin takes the same drop off the
            // presence and not off the packet: `HandleAgentUpdate` returns on
            // `SceneAgent.IsInTransit` at the moment it handles the update
            // (`LLClientView.cs` 8833-8835 at Pin10 `7dbaf74dd6`), and
            // `Body::apply` returns on the word the same way, so the movement
            // waits for the next update instead of landing behind the crossing it
            // belongs to (Q511c).
            //
            // The word sampled is the **presence** word and not this circuit's
            // wider mark, because the frame writes it onto the presence
            // (`frame/inbound.rs`, `avatar.in_transit = update.in_transit`) and
            // the two windows are not the pin's one word. `EntityTransferModule`
            // raises the state machine at 894 when the request is made and the
            // presence pair at 1006-1007 only after `GetTeleportDestinationRegion`
            // (793) resolved the destination and every precondition between them
            // passed; 795-815 returns on a lookup miss leaving both flags alone.
            // A queue that drains inside that window therefore carried `true`
            // onto a presence whose `IsInLocalTransit` was still `false`, which
            // is the pair the `GroupMemberData` cap's guard reads at
            // `BunchOfCaps.cs` 2188-2189 and the one state the pin's movement
            // path cannot produce: it refused a member request for as long as an
            // offline destination's lookup was pending (Q762).
            update.in_transit = self.presence_in_transit;
            if !scene(agent, SceneCall::AgentUpdate(update)).refused() {
                self.pending_update = None;
            }
        }
        if let Some((agent, group)) = self.pending_active_group
            && !scene(agent, SceneCall::ActiveGroup(group)).refused()
        {
            self.pending_active_group = None;
        }
        if let Some((agent, transit, local_transit)) = self.pending_transit
            && !scene(agent, SceneCall::InTransit(transit, local_transit)).refused()
        {
            self.pending_transit = None;
        }
    }

    /// The (260) `setregiondebug` request (Q741). The frame stores the three
    /// `RegionSettings` disable flags, moves `Scene.ScriptsEnabled` and takes
    /// the commands module's physics key
    /// (`EstateManagementModule.cs` 1637-1656). The pin's delegate returns
    /// void, so nothing goes back to the viewer and the answer is dropped; a
    /// refused post is the pin's dropped job, and the connection lives. No
    /// scene, or a stopped frame, changes nothing.
    async fn forward_region_debug(
        &mut self,
        expect: &CircuitExpect,
        debug: crate::estate_owner_message::RegionDebugMessage,
    ) -> Result<(), CircuitError> {
        let Some(scene) = self.login_scene.clone() else {
            return Ok(());
        };
        let _ = scene(expect.agent_id, SceneCall::SetRegionDebug(debug))
            .reply()
            .await;
        Ok(())
    }

    /// The (260) `instantmessage` raise (Q664). The region's arm runs
    /// `SendEstateBlueBoxMessage`'s `TriggerEstateMessage`
    /// (`EstateManagementModule.cs` 1627–1631, 2407–2410): the
    /// `OnEstateMessage` event's in-process delivery, which awaits the frame's
    /// root walk. The pin's delegate returns void, so nothing goes back to the
    /// viewer and the answer is dropped; a refused post is the pin's dropped
    /// job, and the connection lives. No scene changes nothing — and neither
    /// does the event's absent subscriber, the estate module off, which the
    /// region answers the same way.
    async fn forward_estate_blue_box(
        &mut self,
        expect: &CircuitExpect,
        bluebox: crate::estate_owner_message::EstateBlueBoxMessage,
    ) -> Result<(), CircuitError> {
        let Some(scene) = self.login_scene.clone() else {
            return Ok(());
        };
        let _ = scene(expect.agent_id, SceneCall::EstateBlueBox(bluebox))
            .reply()
            .await;
        Ok(())
    }

    /// The (260) `teleporthomeuser` / `kickestate` raise (Q726). The region's arm
    /// runs the `EstateModule` override (`EstateModule.cs` 239–279): send the
    /// prey home or kick it out when it is a root presence of this region, else
    /// post the estate connector's one-user home to the estate's other regions.
    /// The pin's delegate returns void, so nothing goes back to the viewer and
    /// the answer is dropped; a refused post is the pin's dropped job, and the
    /// connection lives. No scene changes nothing.
    async fn forward_estate_home_one(
        &mut self,
        expect: &CircuitExpect,
        prey: Uuid,
        kick: bool,
    ) -> Result<(), CircuitError> {
        let Some(scene) = self.login_scene.clone() else {
            return Ok(());
        };
        let _ = scene(
            expect.agent_id,
            SceneCall::EstateTeleportHomeOne { prey, kick },
        )
        .reply()
        .await;
        Ok(())
    }

    /// The (260) `teleporthomeallusers` raise (Q726). The region's arm runs the
    /// `EstateModule` override (`EstateModule.cs` 281–312): send every root
    /// avatar of this region home and post the estate connector's all-users home
    /// to the estate's other regions. Awaited, as [`forward_estate_home_one`]'s
    /// is; the answer is dropped, as the pin's void delegate's is.
    async fn forward_estate_home_all(
        &mut self,
        expect: &CircuitExpect,
    ) -> Result<(), CircuitError> {
        let Some(scene) = self.login_scene.clone() else {
            return Ok(());
        };
        let _ = scene(expect.agent_id, SceneCall::EstateTeleportHomeAll)
            .reply()
            .await;
        Ok(())
    }

    /// `ParcelPropertiesRequest`. The frame queues every element before this
    /// returns. No scene, or a stopped frame, sends nothing: the packet has
    /// no failure reply.
    async fn forward_parcel_request(
        &self,
        expect: &CircuitExpect,
        request: &ParcelPropertiesRequest,
    ) -> Result<(), CircuitError> {
        let Some(scene) = self.login_scene.clone() else {
            return Ok(());
        };
        let data = &request.parcel_data;
        let _ = scene(
            expect.agent_id,
            SceneCall::ParcelRequest(ParcelQuery {
                west: data.west,
                south: data.south,
                east: data.east,
                north: data.north,
                sequence_id: data.sequence_id,
                snap_selection: data.snap_selection,
            }),
        )
        .reply()
        .await;
        Ok(())
    }

    /// `ParcelAccessListRequest` (Q651). The frame queues the two
    /// `ParcelAccessListReply` packets to this viewer before this returns. No
    /// scene, or a stopped frame, sends nothing: the packet has no failure
    /// reply, and neither has the pin's (`land?.SendAccessList`,
    /// LandManagementModule.cs 680).
    async fn forward_access_request(
        &self,
        expect: &CircuitExpect,
        request: &ParcelAccessListRequest,
    ) -> Result<(), CircuitError> {
        let Some(scene) = self.login_scene.clone() else {
            return Ok(());
        };
        let _ = scene(
            expect.agent_id,
            SceneCall::ParcelAccessRequest {
                local_id: request.data.local_id,
            },
        )
        .reply()
        .await;
        Ok(())
    }

    /// `RequestMultipleObjects`. The frame queues each known part before this
    /// returns. `CacheMissType` is ignored. A different agent or session, no
    /// scene, or a stopped frame sends nothing.
    async fn forward_object_request(
        &self,
        expect: &CircuitExpect,
        request: &RequestMultipleObjects,
    ) -> Result<(), CircuitError> {
        if !same_agent(
            request.agent_data.agent_id,
            request.agent_data.session_id,
            expect,
        ) {
            return Ok(());
        }
        let Some(scene) = self.login_scene.clone() else {
            return Ok(());
        };
        let ids = request
            .object_data
            .iter()
            .take(255)
            .map(|block| block.id)
            .collect();
        let _ = scene(expect.agent_id, SceneCall::Objects(ids))
            .reply()
            .await;
        Ok(())
    }

    /// Forward one `ChatFromViewer` (Q836). The frame runs the region's
    /// registrations over the line first and answers with the poses it has for
    /// the seated ids, so the script hears the line before this task serves the
    /// avatars. No frame, a refused call and any other answer are no poses, as
    /// the pose lookup alone answered: the line then reaches no viewer by
    /// distance, and the listen half ran or did not on the frame's own side.
    async fn viewer_chat(
        &self,
        chat: ferroan_scene::chat::ViewerChat,
        ids: Vec<Uuid>,
    ) -> HashMap<Uuid, [f32; 3]> {
        let Some(scene) = self.login_scene.clone() else {
            return HashMap::new();
        };
        let speaker = chat.speaker;
        match scene(speaker, SceneCall::ViewerChat(chat, ids))
            .reply()
            .await
        {
            Ok(SceneReply::Places(places)) => places,
            _ => HashMap::new(),
        }
    }

    /// `TeleportLocationRequest` for this region. `TeleportStart` and
    /// `TeleportFailed` skip the task queue. `TeleportLocal` is appended
    /// behind avatar terse updates already queued (`f6cc9597ad`).
    /// A second request while a source hop is running is refused here, before
    /// the same-region check, and the hop itself runs on another task.
    ///
    /// The viewer's request and the region's server-initiated teleport (Q482c)
    /// ride one core: `EntityTransferModule.Teleport` runs the same checks and
    /// sends for the script's `RequestTeleportLocation` as for the viewer's
    /// packet, and the flags differ only where the caller's differ — the LSL
    /// and OSSL bodies read at Pin10 all pass `ViaLocation`, which this
    /// handler asks for too.
    async fn local_teleport(
        &mut self,
        sock: &impl DatagramIo,
        to: SocketAddr,
        expect: &CircuitExpect,
        request: &TeleportLocationRequest,
    ) -> Result<(), CircuitError> {
        self.teleport_to(
            sock,
            to,
            expect,
            request.info.region_handle,
            request.info.position.to_array(),
            request.info.look_at.to_array(),
            VIA_LOCATION,
        )
        .await
    }

    /// One command from the agent's server-teleport seat (Q482c): the spec the
    /// frame queued, or a resolution the seat's task pushed back. Three specs
    /// carry an async leg of their own, because the pin reads the grid before
    /// it reaches `Teleport`: `Home` reads `GridUserInfo`
    /// (`EntityTransferModule.cs` 1722-1753), `RegionName` reads
    /// `GetRegionByName` (`Scene.cs` 5402-5419, Q511) and `Landmark` reads
    /// `GetRegionByUUID` (`EntityTransferModule.cs` 1652, Q482e). Each read
    /// runs off this loop, as the source hop's transfer does, with the answer
    /// pushed back onto the same queue.
    async fn server_teleport_command(
        &mut self,
        sock: &impl DatagramIo,
        to: SocketAddr,
        expect: &CircuitExpect,
        command: ServerTeleportCommand,
    ) -> Result<(), CircuitError> {
        match command {
            ServerTeleportCommand::Request(ferroan_scene::ServerTeleport::WithinRegion {
                position,
                look_at,
                flags,
            }) => {
                // The pin's caller passes this region's own handle
                // (`World.RegionInfo.RegionHandle`, `LSLSystemAPI.cs` 4611-4612),
                // and the module's `CompareRegionHandles` decides the rest.
                // The circuit answers the handle from its arrival, so the
                // frame never names one.
                let handle = self.arrival.region_handle;
                self.teleport_to(sock, to, expect, handle, position, look_at, flags)
                    .await
            }
            ServerTeleportCommand::Request(ferroan_scene::ServerTeleport::Region {
                handle,
                position,
                look_at,
                flags,
            }) => {
                self.teleport_to(sock, to, expect, handle, position, look_at, flags)
                    .await
            }
            ServerTeleportCommand::Request(ferroan_scene::ServerTeleport::RegionName {
                name,
                scope,
                position,
                look_at,
                flags,
            }) => {
                let destination = TeleportNameDestination {
                    position,
                    look_at,
                    flags,
                };
                self.teleport_name(name, scope, destination).await
            }
            ServerTeleportCommand::Request(ferroan_scene::ServerTeleport::Landmark {
                region_id,
                region_handle,
                position,
                look_at,
            }) => {
                // The landmark's own handle and position ride with the answer:
                // the pin reduces them against the row the grid answers
                // (`EntityTransferModule.cs` 1660), and the circuit does not
                // hold that row. The flags do not ride: the spec carries none,
                // the pin's two being the module's own (1663, 1667), and
                // [`Self::teleport_landmark_resolved`] adds them.
                let destination = TeleportLandmarkDestination {
                    region_id,
                    region_handle,
                    position,
                    look_at,
                };
                self.teleport_landmark(sock, to, expect, destination).await
            }
            ServerTeleportCommand::Request(
                ferroan_scene::ServerTeleport::RequestLocalTeleport {
                    position,
                    look_at,
                    flags,
                },
            ) => {
                // Q511c, the script door: the presence has already moved and
                // the frame ran every check this path has. One packet and no
                // run behind it, for the reason
                // [`ferroan_scene::ServerTeleport::RequestLocalTeleport`] gives.
                self.send_local_move(expect, position, look_at, flags).await
            }
            ServerTeleportCommand::Request(ferroan_scene::ServerTeleport::Home) => {
                self.teleport_home(sock, to, expect).await
            }
            ServerTeleportCommand::Resolved(outcome) => {
                self.teleport_home_resolved(sock, to, expect, outcome).await
            }
            ServerTeleportCommand::NameResolved {
                name,
                destination,
                outcome,
            } => {
                self.teleport_name_resolved(sock, to, expect, name, destination, outcome)
                    .await
            }
            ServerTeleportCommand::LandmarkResolved {
                destination,
                outcome,
            } => {
                self.teleport_landmark_resolved(sock, to, expect, destination, outcome)
                    .await
            }
            ServerTeleportCommand::LandmarkAssetResolved(outcome) => {
                self.teleport_landmark_asset_resolved(sock, to, expect, outcome)
                    .await
            }
            ServerTeleportCommand::RegionHandleResolved { region_id, outcome } => {
                // Not a send: the reply joins the Land bucket and leaves on its
                // ack gate, as the pin's queue does (`LLClientView.cs` 3833).
                self.teleport_region_handle_resolved(region_id, outcome)
            }
            // The estate handler's pre-start (Q663): `SendTeleportStart(16)`
            // is the pin's queue-and-send on the prey's own client
            // (`EstateRequestHandler.cs` 162 and 196 at Pin10
            // `7dbaf74dd6`), with no checks of its own — the caller gated the
            // presence before it queued, and the packet goes out reliable,
            // the way `HopCommand::Start` sends the transfer's own start.
            ServerTeleportCommand::PreStart(flags) => {
                let _sent = self
                    .send_reliable(sock, &teleport::start_packet(flags))
                    .await?;
                Ok(())
            }
        }
    }

    /// `Scene.RequestTeleportLocation`'s name overload ahead of its
    /// `EntityTransferModule.Teleport` call (`Scene.cs` 5402-5419 at Pin10
    /// `7dbaf74dd6`, Q511): the grid lookup runs on a spawned task whose
    /// answer returns on this seat, the [`Self::teleport_home`] shape and for
    /// the same reason — the pin reaches the lookup from
    /// `Util.FireAndForget`'s thread and not the script's, and Ferroan's
    /// script thread and frame loop must not block on HTTP (D6). One task per
    /// command, its concurrent count bounded by [`MAX_NAME_READS`] and each
    /// task ended by its answer.
    /// The three the sibling commands take and this one does not: the spawn
    /// sends nothing, and the answer comes back on the seat for
    /// [`Self::teleport_name_resolved`] to send from.
    async fn teleport_name(
        &mut self,
        name: Box<str>,
        scope: Uuid,
        destination: TeleportNameDestination,
    ) -> Result<(), CircuitError> {
        // The child refusal `RequestTeleportLocation` does not carry but
        // `Teleport` answers: a child agent is a copy and the module tells
        // its own client (619-627). The seat's own in-transit state is
        // `teleport_to`'s to answer, after the read.
        if self
            .return_slot
            .as_ref()
            .is_some_and(|slot| slot.is_child())
        {
            return Ok(());
        }
        let (Some(source), Some(tx)) = (
            self.name_source.clone(),
            self.teleport_seat.as_ref().map(ServerTeleportSeat::sender),
        ) else {
            // The region installs the seat and the source together; without
            // either the call has nowhere to resolve. C#'s connector throwing
            // kills the script and sends no packet (Scene.cs 5407), so this
            // drops the same way, and the frame's caller already carries its
            // answer.
            return Ok(());
        };
        let name_reads = self.name_reads.clone();
        let waiting = name_reads.fetch_add(1, Ordering::AcqRel);
        if waiting >= MAX_NAME_READS {
            name_reads.fetch_sub(1, Ordering::AcqRel);
            ferroan_diag::drop_bound(
                ferroan_diag::CLIENT_SERVER_TELEPORT_NAME_READS,
                Kind::Hard,
                MAX_NAME_READS as u64,
                waiting as u64 + 1,
                "server teleport",
            );
            return Ok(());
        }
        tokio::spawn(async move {
            // The slot frees when the task ends on any path: the answer sent,
            // the seat closed under it, or the serve that ended while the read
            // ran. The name rides along so the answer lands on the spec it
            // belongs to.
            struct Slot(Arc<AtomicUsize>);
            impl Drop for Slot {
                fn drop(&mut self) {
                    self.0.fetch_sub(1, Ordering::AcqRel);
                }
            }
            let _slot = Slot(name_reads);
            let outcome = source.region_handle_by_name(scope, &name).await;
            match tx.try_send(ServerTeleportCommand::NameResolved {
                name,
                destination,
                outcome,
            }) {
                Ok(()) => {}
                // The queue is full of commands or answers the loop has not
                // drained: the limit, and the readout for it.
                Err(mpsc::error::TrySendError::Full(_)) => {
                    ferroan_diag::drop_bound(
                        ferroan_diag::CLIENT_SERVER_TELEPORT_QUEUE,
                        Kind::Hard,
                        crate::server_teleport::SERVER_TELEPORT_QUEUE as u64,
                        crate::server_teleport::SERVER_TELEPORT_QUEUE as u64 + 1,
                        "server teleport",
                    );
                }
                // The seat ended while the read ran: the serve is over, and
                // with it the agent's place here. Dropped silently, as
                // `teleport_home`'s own push-back is.
                Err(mpsc::error::TrySendError::Closed(_)) => {}
            }
        });
        Ok(())
    }

    /// The name resolution's answer: `Scene.RequestTeleportLocation`'s own
    /// zero-handle refusal (5411-5417), whose sentence interpolates the name
    /// the caller asked for, and what remains is
    /// `EntityTransferModule.Teleport(sp, regionHandle, position, lookAt,
    /// teleportFlags)` (5419) with the flags the body passed — its own child
    /// and in-transit checks included, since the read may have taken long
    /// enough for a viewer request to start a hop meanwhile. A failed read
    /// sends nothing, as C#'s exception does.
    async fn teleport_name_resolved(
        &mut self,
        sock: &impl DatagramIo,
        to: SocketAddr,
        expect: &CircuitExpect,
        name: Box<str>,
        destination: TeleportNameDestination,
        outcome: TeleportNameOutcome,
    ) -> Result<(), CircuitError> {
        let handle = match outcome {
            TeleportNameOutcome::Found(handle) => handle,
            TeleportNameOutcome::NotFound => {
                let reason = teleport::fail_region_not_found(&name);
                return self.send_teleport_failed(sock, to, expect, &reason).await;
            }
            TeleportNameOutcome::Failed => return Ok(()),
        };
        self.teleport_to(
            sock,
            to,
            expect,
            handle,
            destination.position,
            destination.look_at,
            destination.flags,
        )
        .await
    }

    /// `EntityTransferModule.RequestTeleportLandmark` ahead of its two
    /// `RequestTeleportLocation` calls (`EntityTransferModule.cs` 1643-1668 at
    /// Pin10 `7dbaf74dd6`, Q482e): the grid lookup runs on a spawned task
    /// whose answer returns on this seat, the [`Self::teleport_name`] shape and
    /// for the same reason — the pin reaches the lookup from the viewer's own
    /// packet thread (`LLClientView.cs` 10754 invoking the method the module
    /// subscribed at 539) and not from a thread Ferroan may block, and
    /// Ferroan's frame loop and circuit loop must not block on HTTP (D6). One
    /// task per command, its concurrent count bounded by
    /// [`MAX_LANDMARK_READS`] and each task ended by its answer.
    /// The three the sibling commands take and this one does not: the spawn
    /// sends nothing, and the answer comes back on the seat for
    /// [`Self::teleport_landmark_resolved`] to reduce and send from.
    ///
    /// The script path this leg serves reaches the pin through
    /// `Scene.RequestTeleportLandmark` (5453-5472 at Pin10 `7dbaf74dd6`), the
    /// wrapper `llTeleportAgent`'s landmark leg calls (`LSLSystemAPI.cs`
    /// 4634) and `LSL_Api.cs` 5704 calls too: an agent already in transit is
    /// answered `FAIL_INCOMPLETE` (5466-5469) and the method returns before
    /// the module, so no grid read starts for it. The wrapper does not look
    /// at the child flag, so the sentence goes out for a child in transit as
    /// well; the module's own guards (1648-1650) answer the same state — and
    /// `IsChildAgent` — silently, and sit behind the wrapper on this path.
    /// This leg repeats the wrapper's order: the sentence before the read,
    /// the child's silence after it. The viewer's `OnTeleportLandmarkRequest`
    /// goes to the module's two-argument overload (1638-1641) and never to
    /// the wrapper, so a viewer landmark request does not ride this branch at
    /// all: [`Self::teleport_landmark_viewer`] carries the module's own silent
    /// guard for it, and the two legs share the read below.
    ///
    /// The name leg and this one answer the state with the same sentence;
    /// where the check sits differs with the pin's two paths. The name leg's
    /// `Scene.RequestTeleportLocation` overload answers `FAIL_INCOMPLETE`
    /// before its read (`Scene.cs` 5395-5399), and [`Self::teleport_to`]
    /// sends it after its read, so the name leg's packet is the pin's
    /// whichever side of the read the check sits on; this leg's wrapper
    /// answers before the module at all, and the check sits here so an agent
    /// in transit spends no grid read.
    ///
    /// [`Self::teleport_to`]'s post-read in-transit check stays: an agent that
    /// becomes in transit *while* the read runs is refused there with
    /// `FAIL_INCOMPLETE`, the packet the pin's 5444 answers for that state.
    ///
    /// The `IsNPC` half of the same guard has no counterpart to read here.
    /// Ferroan seats an NPC with no viewer circuit
    /// (`ferroan_scene::npc::PresenceType::Npc`), so an NPC never opens a
    /// circuit, never seats on the hub and never reaches this arm; the check
    /// would be unreachable rather than wrong, and inventing a presence flag
    /// on the circuit to carry it would cross the frame/circuit line D39 draws.
    async fn teleport_landmark(
        &mut self,
        sock: &impl DatagramIo,
        to: SocketAddr,
        expect: &CircuitExpect,
        destination: TeleportLandmarkDestination,
    ) -> Result<(), CircuitError> {
        // The `Scene` wrapper's guard, ahead of the module's: this leg's
        // script path reaches `Scene.RequestTeleportLandmark`
        // (`Scene.cs` 5453-5472 at Pin10), which answers an agent already in
        // transit with `FAIL_INCOMPLETE` (5466-5469) and returns before the
        // module, so no grid read starts. The wrapper does not look at the
        // child flag, so the sentence goes out for a child in transit too;
        // see the doc above.
        if self.in_transit {
            return self
                .send_teleport_failed(sock, to, expect, FAIL_INCOMPLETE)
                .await;
        }
        // The child refusal the pin's guard at 1649 carries and the wrapper
        // leaves to it: a child agent that is not in transit is a copy and
        // the module returns silently, telling its own client nothing here.
        // `Teleport`'s own child leg (619-627) is what answers the packet,
        // after the read.
        if self
            .return_slot
            .as_ref()
            .is_some_and(|slot| slot.is_child())
        {
            return Ok(());
        }
        self.start_landmark_read(destination).await
    }

    /// The viewer's own leg of the same module method, and the one
    /// `EntityTransferModule.RequestTeleportLandmark` (1643-1652 at Pin10
    /// `7dbaf74dd6`) answers when the caller is the viewer rather than a
    /// script: [`Self::teleport_landmark_asset_resolved`] reaches it once the
    /// landmark asset is decoded.
    ///
    /// The module's guard and the `Scene` wrapper's are not the same guard, and
    /// the difference is the whole of this method. The wrapper answers an agent
    /// already in transit `FAIL_INCOMPLETE` (`Scene.cs` 5466-5469); the module —
    /// which is what the viewer's `OnTeleportLandmarkRequest` reaches,
    /// subscribed at `EntityTransferModule.cs` 539 and invoked at
    /// `LLClientView.cs` 10754 — returns **silently** for the same agent
    /// (1649-1650), and so for a child agent and an NPC beside it. A viewer who
    /// asks for a landmark while a teleport is already running therefore spends
    /// the asset read and gets no packet, which is what the pin does. The
    /// sentence the script leg sends belongs to `llTeleportAgent` and the `os*`
    /// callers behind the wrapper, and sending it here would tell this viewer a
    /// refusal the grid never gave.
    ///
    /// The guard sits after the decode and before the destination read because
    /// that is the pin's order: `HandleTeleportLandmarkRequest` reads the asset
    /// at 10717 and only then invokes the module at 10754, whose first act is
    /// the guard at 1649. Ahead of the decode it would skip a read the pin
    /// runs; behind the lookup it would run a lookup the pin does not.
    async fn teleport_landmark_viewer(
        &mut self,
        destination: TeleportLandmarkDestination,
    ) -> Result<(), CircuitError> {
        // Both halves of the module's guard answer silence, and they are one
        // test there (1649): `sp.IsInTransit || sp.IsChildAgent || sp.IsNPC`.
        // The NPC half has no counterpart to read here for the reason
        // `teleport_landmark`'s doc gives — Ferroan seats an NPC with no viewer
        // circuit — and `sp == null || sp.IsDeleted` is this serve's own
        // liveness, the same reading `ServiceThrottleModule`'s `client.IsActive`
        // gate takes.
        if self.in_transit
            || self
                .return_slot
                .as_ref()
                .is_some_and(|slot| slot.is_child())
        {
            return Ok(());
        }
        self.start_landmark_read(destination).await
    }

    /// The destination read both landmark legs share: the
    /// `GetRegionByUUID(UUID.Zero, lm.RegionID)` the module makes at
    /// `EntityTransferModule.cs` 1652, on a spawned task whose answer returns
    /// on this seat for [`Self::teleport_landmark_resolved`] to reduce and
    /// send from. Neither leg's guard is in here — the two guards differ, and
    /// each applies its own before the read leaves.
    async fn start_landmark_read(
        &mut self,
        destination: TeleportLandmarkDestination,
    ) -> Result<(), CircuitError> {
        let (Some(source), Some(tx)) = (
            self.landmark_source.clone(),
            self.teleport_seat.as_ref().map(ServerTeleportSeat::sender),
        ) else {
            // The region installs the seat and the sources together; without
            // either the call has nowhere to resolve. The pin's null-region
            // leg sends "Landmark region not found" (1653-1657), but that is
            // the grid's answer and not the region's: a circuit the region has
            // not armed has no seat to push an answer onto either, so this
            // drops the same way the name leg's does, and the frame's caller
            // already carries its answer.
            return Ok(());
        };
        let landmark_reads = self.landmark_reads.clone();
        let waiting = landmark_reads.fetch_add(1, Ordering::AcqRel);
        if waiting >= MAX_LANDMARK_READS {
            landmark_reads.fetch_sub(1, Ordering::AcqRel);
            ferroan_diag::drop_bound(
                ferroan_diag::CLIENT_SERVER_TELEPORT_LANDMARK_READS,
                Kind::Hard,
                MAX_LANDMARK_READS as u64,
                waiting as u64 + 1,
                "server teleport",
            );
            return Ok(());
        }
        tokio::spawn(async move {
            // The slot frees when the task ends on any path: the answer sent,
            // the seat closed under it, or the serve that ended while the read
            // ran. The destination rides along so the answer lands on the spec
            // it belongs to, and the region id goes to the read out of it.
            struct Slot(Arc<AtomicUsize>);
            impl Drop for Slot {
                fn drop(&mut self) {
                    self.0.fetch_sub(1, Ordering::AcqRel);
                }
            }
            let _slot = Slot(landmark_reads);
            let outcome = source.region_by_uuid(destination.region_id).await;
            match tx.try_send(ServerTeleportCommand::LandmarkResolved {
                destination,
                outcome,
            }) {
                Ok(()) => {}
                // The queue is full of commands or answers the loop has not
                // drained: the limit, and the readout for it.
                Err(mpsc::error::TrySendError::Full(_)) => {
                    ferroan_diag::drop_bound(
                        ferroan_diag::CLIENT_SERVER_TELEPORT_QUEUE,
                        Kind::Hard,
                        crate::server_teleport::SERVER_TELEPORT_QUEUE as u64,
                        crate::server_teleport::SERVER_TELEPORT_QUEUE as u64 + 1,
                        "server teleport",
                    );
                }
                // The seat ended while the read ran: the serve is over, and
                // with it the agent's place here. Dropped silently, as
                // `teleport_name`'s own push-back is.
                Err(mpsc::error::TrySendError::Closed(_)) => {}
            }
        });
        Ok(())
    }

    /// The landmark resolution's answer: the pin's two branches at
    /// `EntityTransferModule.cs` 1660-1667. A grid miss is its own
    /// `SendTeleportFailed("Landmark region not found")` (1656). A row the
    /// grid answers is reduced through `Util.CompareRegionHandles` against
    /// *that row's* rectangle — the landmark's own handle and position in, the
    /// row's world location and size as the rectangle (`Util.cs` 484-496) —
    /// and the reduced offset (1662) or the landmark's own position (1666)
    /// then rides `RequestTeleportLocation` with the row's handle and the
    /// pin's own `SetLastToTarget | ViaLandmark` (1663, 1667) — a pair this
    /// arm adds, because the spec carries no flags and the pin's two are the
    /// module's and not the script's. The circuit does the reduction because
    /// the grid source supplies the rectangle and the circuit holds the one
    /// rule. A failed read answers the miss's own sentence, and so does the grid
    /// miss beside it, because the pin has one answer for both: its connector
    /// catches its own transport failure and returns null
    /// (`GridServicesConnector.cs` 229-248, the catch at 243 and the
    /// `return null` at 248), 1653 tests that null and 1656 sends the sentence.
    /// [`LandmarkRegionOutcome::Failed`] keeps the outage apart from a grid with
    /// no such region for the region's log and not for the wire, which is how
    /// [`LandmarkAssetOutcome::Failed`] and [`HomeOutcome::Failed`] read as well.
    ///
    /// The review's finding 2 named all three doors and asked that each viewer
    /// request finish with its stage-specific answer. This arm was still silent
    /// when the other two were applied, on the recorded ground that the command
    /// had left the seat queue by the time the failure reached the source. That
    /// ground does not hold here: the seat carries the answer back to this loop,
    /// which holds the viewer's socket and identity, so the sentence is sendable
    /// and the pin sends it — on the script leg too, since
    /// `Scene.RequestTeleportLandmark` reaches the same 1652-1657 at 5472 and
    /// the `remoteClient` it hands the module is the viewer's.
    ///
    /// The name leg's own `Failed` arm stays as it is. It is a different pin
    /// call site — the `string regionName` overload of
    /// `Scene.RequestTeleportLocation` and its zero-handle refusal at
    /// `Scene.cs` 5412-5417 — the review did not name it, and its sentence
    /// interpolates the name the caller asked for, so carrying this one across
    /// would settle a door no finding asked about. `docs/found/Q916.md` records
    /// it. The test reads the sentence out of the recording's
    /// `landmark-region-not-found` row rather than restating it.
    async fn teleport_landmark_resolved(
        &mut self,
        sock: &impl DatagramIo,
        to: SocketAddr,
        expect: &CircuitExpect,
        destination: TeleportLandmarkDestination,
        outcome: LandmarkRegionOutcome,
    ) -> Result<(), CircuitError> {
        let (handle, position) = match outcome {
            LandmarkRegionOutcome::Found {
                handle,
                world_x,
                world_y,
                size_x,
                size_y,
            } => {
                let reduced = teleport::compare_region_handles(
                    destination.region_handle,
                    destination.position,
                    world_x,
                    world_y,
                    size_x,
                    size_y,
                );
                // `else //region may had move to other grid slot. assume the lm
                // position is good` (1665): the compare failed, so the
                // landmark's own position is the destination.
                (handle, reduced.unwrap_or(destination.position))
            }
            // `info == null` (1653), and with it the connector's null for a
            // transport failure (`GridServicesConnector.cs` 229-248, the catch
            // at 243 and the `return null` at 248). The pin has one answer for
            // both, so the two variants share one arm and one sentence: 1656's.
            LandmarkRegionOutcome::NotFound | LandmarkRegionOutcome::Failed => {
                return self
                    .send_teleport_failed(sock, to, expect, teleport::LANDMARK_NO_REGION)
                    .await;
            }
        };
        self.teleport_to(
            sock,
            to,
            expect,
            handle,
            position,
            destination.look_at,
            // The module's own pair, not the caller's: both branches of
            // 1660-1667 hand `RequestTeleportLocation`
            // `SetLastToTarget | ViaLandmark` (1663, 1667), whatever flags the
            // script behind the landmark passed. The home leg adds its own pair
            // the same way (`EntityTransferModule.TeleportHome` 1753-1754).
            teleport::SET_LAST_TO_TARGET | teleport::VIA_LANDMARK,
        )
        .await
    }

    /// `EntityTransferModule.TeleportHome` ahead of its `Teleport` call
    /// (1679-1757): the child and in-transit refusals are the circuit's, and
    /// the `GridUserInfo` and `GetRegionByUUID` reads run on a spawned task
    /// whose answer returns on this seat. The pin runs them synchronously on
    /// the script thread; Ferroan's script thread must not block on HTTP, and
    /// the loop must not stall on it either, so the read leaves the loop and
    /// comes back — one task per command, its concurrent count bounded by
    /// [`MAX_HOME_READS`] and each task ended by its answer, the shape
    /// `begin_hop`'s transfer task has.
    async fn teleport_home(
        &mut self,
        sock: &impl DatagramIo,
        to: SocketAddr,
        expect: &CircuitExpect,
    ) -> Result<(), CircuitError> {
        // `TeleportHome` answers a child agent `false` with no packet for the
        // agent's own client (1702-1709); the notsame alert belongs to another
        // client's call, which this door is not.
        if self
            .return_slot
            .as_ref()
            .is_some_and(|slot| slot.is_child())
        {
            return Ok(());
        }
        if self.in_transit {
            // TeleportHome's own sentence (1716), not the
            // `RequestTeleportLocation` one the module answers later.
            let failed = teleport::failed_packet(expect.agent_id, teleport::HOME_IN_TRANSIT);
            return self.send_message(sock, to, &failed, true).await;
        }
        let (Some(home), Some(tx)) = (
            self.home_source.clone(),
            self.teleport_seat.as_ref().map(ServerTeleportSeat::sender),
        ) else {
            // The region installs the seat and the source together; without
            // either the call has nowhere to resolve. C#'s connector throwing
            // kills the script and sends no packet (1722); this drops the same
            // way, and the frame's caller already carries its answer.
            return Ok(());
        };
        // A command drained into a read has left the queue, so the queue's
        // bound does not bound the reads: the in-flight count is its own,
        // the `client.group-updates` shape. The slot goes up here, before the
        // spawn, and the task frees it when it ends. A command past the cap
        // is dropped with a readout and no packet, as the pin's connector
        // exception drops its command (1722).
        let home_reads = self.home_reads.clone();
        let waiting = home_reads.fetch_add(1, Ordering::AcqRel);
        if waiting >= MAX_HOME_READS {
            home_reads.fetch_sub(1, Ordering::AcqRel);
            ferroan_diag::drop_bound(
                ferroan_diag::CLIENT_SERVER_TELEPORT_HOME_READS,
                Kind::Hard,
                MAX_HOME_READS as u64,
                waiting as u64 + 1,
                "server teleport",
            );
            return Ok(());
        }
        let agent = expect.agent_id;
        tokio::spawn(async move {
            // The slot frees when the task ends on any path: the answer sent,
            // the seat closed under it, or the serve that ended while the read
            // ran.
            struct Slot(Arc<AtomicUsize>);
            impl Drop for Slot {
                fn drop(&mut self) {
                    self.0.fetch_sub(1, Ordering::AcqRel);
                }
            }
            let _slot = Slot(home_reads);
            let outcome = home.home(agent).await;
            match tx.try_send(ServerTeleportCommand::Resolved(outcome)) {
                Ok(()) => {}
                // The queue is full of commands or answers the loop has not
                // drained: the limit, and the readout for it.
                Err(mpsc::error::TrySendError::Full(_)) => {
                    ferroan_diag::drop_bound(
                        ferroan_diag::CLIENT_SERVER_TELEPORT_QUEUE,
                        Kind::Hard,
                        crate::server_teleport::SERVER_TELEPORT_QUEUE as u64,
                        crate::server_teleport::SERVER_TELEPORT_QUEUE as u64 + 1,
                        "server teleport",
                    );
                }
                // The seat ended while the read ran: the serve is over, and
                // with it the agent's place here. C#'s answer would land on a
                // scene that dropped the presence; this drops the same way,
                // and silently — the ended seat is the lifecycle, not the
                // queue's limit, and `deliver`'s Closed arm answers it the
                // same way.
                Err(mpsc::error::TrySendError::Closed(_)) => {}
            }
        });
        Ok(())
    }

    /// The home resolution's answer: the pin's three refusals carry its own
    /// `SendTeleportFailed` sentences (1728, 1738, 1749 — "Home set not" is
    /// the pin's own missing-object wording, kept and recorded in
    /// `docs/TRANQUILLITY_BUGS.md`), and a failed read answers the sentence of
    /// the stage that failed: the pin's connectors catch their own exception and
    /// return null (`GridUserServicesConnector.cs` 240,
    /// `GridServicesConnector.cs` 248), and that null is the refusal at 1723 or
    /// 1743, so the viewer hears "Your home region not found" or "Home region
    /// not found" for an outage exactly as it hears them for the nulls. What
    /// remains is `Teleport(sp, regionInfo
    /// .RegionHandle, uinfo.HomePosition, uinfo.HomeLookAt, SetLastToTarget |
    /// ViaHome)` (1753-1754), which is the core with those flags — its own
    /// child and in-transit checks included, since the read may have taken
    /// long enough for a viewer request to start a hop meanwhile.
    async fn teleport_home_resolved(
        &mut self,
        sock: &impl DatagramIo,
        to: SocketAddr,
        expect: &CircuitExpect,
        outcome: HomeOutcome,
    ) -> Result<(), CircuitError> {
        let (handle, position, look_at) = match outcome {
            HomeOutcome::Found(info) => (info.handle, info.position, info.look_at),
            HomeOutcome::NoUser => {
                return self
                    .send_teleport_failed(sock, to, expect, teleport::HOME_NO_USER)
                    .await;
            }
            HomeOutcome::NoHomeSet => {
                return self
                    .send_teleport_failed(sock, to, expect, teleport::HOME_NO_HOME_SET)
                    .await;
            }
            HomeOutcome::NoRegion => {
                return self
                    .send_teleport_failed(sock, to, expect, teleport::HOME_NO_REGION)
                    .await;
            }
            HomeOutcome::Failed(read) => {
                // The connector's null for an outage, which is the refusal the
                // matching arm above sends: `uinfo == null` at 1723 for the user
                // read and `regionInfo == null` at 1743 for the region read.
                let reason = match read {
                    HomeFailedRead::UserInfo => teleport::HOME_NO_USER,
                    HomeFailedRead::Region => teleport::HOME_NO_REGION,
                };
                return self.send_teleport_failed(sock, to, expect, reason).await;
            }
        };
        self.teleport_to(
            sock,
            to,
            expect,
            handle,
            position,
            look_at,
            teleport::SET_LAST_TO_TARGET | teleport::VIA_HOME,
        )
        .await
    }

    /// One `TeleportFailed` for the viewer this circuit serves.
    async fn send_teleport_failed(
        &mut self,
        sock: &impl DatagramIo,
        to: SocketAddr,
        expect: &CircuitExpect,
        reason: &str,
    ) -> Result<(), CircuitError> {
        let failed = teleport::failed_packet(expect.agent_id, reason);
        self.send_message(sock, to, &failed, true).await
    }

    /// The checks and sends both teleport doors share: the viewer's
    /// `TeleportLocationRequest` and the region's server-initiated spec.
    /// `EntityTransferModule.Teleport` (612-695) runs them for every caller —
    /// the child and in-transit refusals, the frozen region, the same-region
    /// landing or the far hop — and `Teleport`'s `Godlike` fold applies here
    /// too, off the region's cached godlike flag as it does for the viewer's
    /// request.
    #[allow(clippy::too_many_arguments)]
    async fn teleport_to(
        &mut self,
        sock: &impl DatagramIo,
        to: SocketAddr,
        expect: &CircuitExpect,
        handle: u64,
        position: [f32; 3],
        look_at: [f32; 3],
        flags: u32,
    ) -> Result<(), CircuitError> {
        let Some(region) = self.arrival.teleport.clone() else {
            let failed = teleport::failed_packet(expect.agent_id, FAIL_PROCESS);
            return self.send_message(sock, to, &failed, true).await;
        };
        if self.in_transit {
            let failed = teleport::failed_packet(expect.agent_id, FAIL_INCOMPLETE);
            return self.send_message(sock, to, &failed, true).await;
        }
        if self
            .return_slot
            .as_ref()
            .is_some_and(|slot| slot.is_child())
        {
            let failed = teleport::failed_packet(expect.agent_id, teleport::FAIL_CHILD);
            return self.send_message(sock, to, &failed, true).await;
        }
        // The circuit only decides whether this request stays here, and then
        // forwards it. The frame owns the landing and the IsFlying flag. The
        // source hop does not write the local pose: the destination
        // coordinates stay on the request.
        let Some(offset) = teleport::region_offset(handle, position, &region) else {
            if self.source_hop.is_some() {
                self.begin_hop_for(expect, handle, position, look_at, flags, to, &region);
            } else {
                let failed = teleport::failed_packet(expect.agent_id, FAIL_PROCESS);
                self.send_message(sock, to, &failed, true).await?;
            }
            return Ok(());
        };
        if !region.allow_movement {
            let failed = teleport::failed_packet(expect.agent_id, teleport::FAIL_FROZEN);
            self.send_message(sock, to, &failed, true).await?;
            return Ok(());
        }
        // TeleportStart needs a real send slot before we move the presence.
        self.check_reliable_room()?;
        if self.pending_teleports >= MAX_PENDING_TELEPORTS {
            ferroan_diag::refuse(
                ferroan_diag::UDP_PENDING_TELEPORTS,
                Kind::Hard,
                MAX_PENDING_TELEPORTS as u64,
                self.pending_teleports as u64 + 1,
                "udp",
            );
            let failed = teleport::failed_packet(expect.agent_id, FAIL_INCOMPLETE);
            self.send_message(sock, to, &failed, true).await?;
            return Ok(());
        }
        let mut flags = flags;
        if region.godlike {
            flags |= GODLIKE;
        }
        let moved = match self
            .teleport_scene(expect.agent_id, &region, offset, look_at, flags)
            .await
        {
            Ok(moved) => moved,
            Err(_) => {
                let failed = teleport::failed_packet(expect.agent_id, FAIL_PROCESS);
                self.send_message(sock, to, &failed, true).await?;
                return Ok(());
            }
        };
        self.send_local(sock, to, expect, &region, &moved).await?;
        Ok(())
    }

    async fn send_local(
        &mut self,
        sock: &impl DatagramIo,
        to: SocketAddr,
        expect: &CircuitExpect,
        region: &crate::teleport::TeleportRegion,
        moved: &SceneMove,
    ) -> Result<(), CircuitError> {
        let start = teleport::start_packet(moved.flags);
        self.send_message(sock, to, &start, true).await?;
        let local =
            teleport::local_packet(expect.agent_id, moved.position, moved.look_at, moved.flags);
        self.enqueue_task(&local)?;
        self.arrival.position = moved.position;
        self.arrival.look_at = moved.look_at;
        *region
            .position
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = moved.position;
        Ok(())
    }

    /// Q511c's script door, and the one server-teleport command that is a
    /// packet and not a run: [`ferroan_scene::ServerTeleport::RequestLocalTeleport`].
    ///
    /// `ScenePresence.LocalTeleport` (`ScenePresence.cs` 1988 at Pin10
    /// `7dbaf74dd6`) calls `ControllingClient.SendLocalTeleport(newpos, lookat,
    /// tpflags)` and nothing else, and `LLClientView.SendLocalTeleport` (2242-2256)
    /// puts one `TeleportLocal` packet on `ThrottleOutPacketType.Task` — the
    /// queued category, behind any terse update already built, which is what
    /// [`Self::enqueue_task`] is and why the pin's own comment there says so
    /// (the snap-back a skipped throttle caused). So this sends no
    /// `TeleportStart`: the one in front of [`Self::send_local`] belongs to
    /// `EntityTransferModule.TeleportAgentWithinRegion` (752), the viewer's door,
    /// and `LocalTeleport` never reaches the entity-transfer module.
    ///
    /// Nor does it run the checks [`Self::teleport_to`] does. The handle compare,
    /// the `in_transit` and child-agent refusals, the movement freeze and the
    /// `Godlike` fold are all the module's, and the pin runs none of them on
    /// this path — `tpflags` is built from `ViaLocation` and `IsFlying` alone
    /// (1962-1964) and the circuit adds nothing to it. The one bound kept is the
    /// pending-teleport count, because a script can call `osLocalTeleportAgent`
    /// in a loop and the queue would otherwise grow without limit; the pin sets
    /// no bound and the refusal is silent, as every refusal on this path is —
    /// no `TeleportFailed` packet goes out, and the frame has already written the
    /// pose, so the viewer's next terse update puts it right.
    ///
    /// No socket and no address, which is the only reason this helper's shape
    /// differs from [`Self::send_local`]'s: the packet is queued and the seat's
    /// own flush sends it, so nothing leaves here and there is nothing to send
    /// to.
    async fn send_local_move(
        &mut self,
        expect: &CircuitExpect,
        position: [f32; 3],
        look_at: [f32; 3],
        flags: u32,
    ) -> Result<(), CircuitError> {
        if self.pending_teleports >= MAX_PENDING_TELEPORTS {
            ferroan_diag::refuse(
                ferroan_diag::UDP_PENDING_TELEPORTS,
                Kind::Hard,
                MAX_PENDING_TELEPORTS as u64,
                self.pending_teleports as u64 + 1,
                "udp",
            );
            return Ok(());
        }
        let local = teleport::local_packet(expect.agent_id, position, look_at, flags);
        self.enqueue_task(&local)?;
        // The seat's own copy of where the avatar is, and the region's shared
        // one, both following the pose the frame already wrote. `arrival.teleport`
        // is `Some` for every seated agent (`circuit_dispatch.rs` 792, and the
        // source hop's own seat at 1395); a seat without one has no shared
        // position to keep and still gets its packet, which is the pin's answer.
        self.arrival.position = position;
        self.arrival.look_at = look_at;
        if let Some(region) = self.arrival.teleport.clone() {
            *region
                .position
                .lock()
                .unwrap_or_else(|poison| poison.into_inner()) = position;
        }
        Ok(())
    }

    /// The far half of [`Self::teleport_to`]: the transfer task the source hop
    /// runs, for the viewer's request and the region's server-initiated spec
    /// alike. `DoTeleportInternal` sends its `TeleportStart` from the same
    /// place for both callers (`EntityTransferModule.cs` 1013-1015); the
    /// flags carry whatever the caller passed, folded with `Godlike` here as
    /// `Teleport` folds it (628-633).
    #[allow(clippy::too_many_arguments)]
    fn begin_hop_for(
        &mut self,
        expect: &CircuitExpect,
        handle: u64,
        position: [f32; 3],
        look_at: [f32; 3],
        flags: u32,
        to: SocketAddr,
        region: &crate::teleport::TeleportRegion,
    ) {
        let (Some(hop), Some(tx)) = (self.source_hop.clone(), self.hop_tx.clone()) else {
            return;
        };
        let mut flags = flags;
        if region.godlike {
            flags |= GODLIKE;
        }
        // `else if (sp.Flying)` and `CopyTo`'s camera center and rotations:
        // asked now, so the answer follows every AgentUpdate already queued.
        // Later updates are dropped while in transit.
        let departure = self
            .login_scene
            .as_ref()
            .map(|scene| scene(expect.agent_id, SceneCall::Departure));
        let mut hop_request = HopRequest {
            agent_id: expect.agent_id,
            session_id: expect.session_id,
            region_handle: handle,
            position,
            look_at,
            flags,
            client_ip: to.ip().to_string(),
            pose: HopPose::default(),
            throttle: self.throttle.clone(),
            attachments: Vec::new(),
        };
        // The circuit's own mark that a hop is running, raised on the request
        // and cleared on the settle. The pin keeps two windows apart and this is
        // the wider one: `EntityTransferModule.DoTeleport` raises
        // `m_entityTransferStateMachine.SetInTransit` when the request is *made*
        // (894, ahead of the destination lookup at 793) and resets it in the
        // `finally` at 918 however the transfer ended, and that is what stops a
        // second request starting a second hop while the first is still
        // resolving its destination. The **presence** pair is the narrower word
        // and is not raised here (Q762).
        self.in_transit = true;
        // A far hop clears the wearables the viewer was seated with, and the
        // circuit re-seats them from the arrival snapshot when the child create
        // answers.
        self.bake = None;
        // The agent the failure and settle packets name. `HopCommand::Failed`
        // reaches this circuit before the transfer reaches its transition,
        // because `EntityTransferModule.cs` 801 and 828 send `SendTeleportFailed`
        // for a destination the grid does not know and for a final destination
        // it cannot resolve.
        self.hop_agent = expect.agent_id;
        self.note_slot_transit(true);
        // The presence pair the `GroupMemberData` cap's guard reads at
        // `BunchOfCaps.cs` 2188-2189 is **not** published here. The pin raises
        // `IsInLocalTransit` and `IsInTransit` at 1006-1007, after the
        // destination lookup at 793 and after every precondition, and a mark
        // taken from the requested handle before the lookup resolved it
        // suppressed a valid member request for as long as an offline
        // destination's lookup was pending -- and decoding that handle read the
        // wrong region and narrowed the tile to 16 bits besides, so a resolved
        // local destination at tile Y=65536 read as zero. The region code
        // reaches the pinned transition and sends the resolved word with the
        // start it reaches; [`Self::apply_hop`] publishes the pair from there
        // (Q762).
        let out = HopOut::new(tx);
        tokio::spawn(async move {
            let _settle = SettleOnDrop(out.clone());
            if let Some(departure) = departure
                && let Ok(SceneReply::Departure(departure)) = departure.reply().await
            {
                if departure.flying {
                    hop_request.flags |= IS_FLYING;
                }
                hop_request.pose = departure.pose;
                hop_request.attachments = departure.attachments;
            }
            hop.start(hop_request, out).await;
        });
    }

    /// The (366) member blocks the task outbox has room for, cut off the held
    /// lists in the order the lists arrived and admitted one block at a time
    /// (Q762, `udp.group-member-hold`).
    ///
    /// The pin loses no block of a member list however long it is:
    /// `HandleGroupMembersRequest` reads `members.Count` once
    /// (`LLClientView.cs` 11950), writes that number into every block's
    /// `GroupData.MemberCount` (11967) and walks the whole list with
    /// `while (indx < memberCount)` (11952), and every packet it builds goes to
    /// `EnqueueOutgoing`, which appends to an unbounded queue
    /// (`LLUDPClient.cs` 156, 513-528). The outbox is bounded and its refusal
    /// answered success to this caller, so the tail used to vanish while every
    /// block that did queue advertised the whole list; it waits here instead and
    /// leaves as [`Self::drain_task`] empties the outbox.
    ///
    /// The head list goes first and a block the outbox cannot carry stops the
    /// pass, so no list is passed by the one behind it and the order the handler
    /// wrote is the order the viewer reads — the policy [`Self::held_avatar`]
    /// and [`State::held_map`] both follow. A block the encoder cannot carry at
    /// all is cut past rather than held, because no room will ever fit it and
    /// `encode_payload` has already reported which bound it ran into.
    fn take_member_blocks(&mut self) {
        loop {
            // An exhausted list leaves the queue, so the next pass starts on the
            // one behind it and a list that has fully gone costs nothing further.
            if self
                .held_members
                .front()
                .is_some_and(|hold| hold.rows.is_empty())
            {
                self.held_members.pop_front();
                continue;
            }
            match self.cut_next_member_block() {
                MemberCut::Empty => return,
                // A block the encoder could not carry at all leaves the list with
                // the readout `encode_payload` already wrote, and the pass goes on
                // to the next one rather than looping on a block it cannot cut.
                MemberCut::Lost(rows) => {
                    if let Some(hold) = self.held_members.front_mut() {
                        hold.rows.drain(..rows);
                    }
                }
                MemberCut::Block(MemberBlock { payloads, rows }) => {
                    if self.admits_whole(payloads.0.len()).is_err() {
                        // The rows stay on the head list and the pass stops, so
                        // the list leaves in the order it arrived. Nothing is
                        // refused and `refuse_whole_message`'s two readouts are
                        // not raised: the outbox took no message away, and what
                        // happened instead is this circuit's own.
                        self.report_member_hold();
                        return;
                    }
                    self.pending_task.extend(payloads);
                    if let Some(hold) = self.held_members.front_mut() {
                        hold.rows.drain(..rows);
                    }
                }
            }
        }
    }

    /// The hold's readout for a block that waits: once per list and not once per
    /// pass the list stays held, the shape [`HeldMap::reported`] follows and the
    /// reason [`HeldMembers::reported`] is on the hold rather than beside it.
    fn report_member_hold(&mut self) {
        let Some(hold) = self.held_members.front_mut() else {
            return;
        };
        if hold.reported {
            return;
        }
        hold.reported = true;
        let agent = hold.agent_id.to_string();
        ferroan_diag::hit(&ferroan_diag::Hit {
            id: UDP_GROUP_MEMBER_HOLD,
            kind: Kind::Soft,
            configured: MAX_MEMBER_HELD_ROWS as u64,
            observed: hold.rows.len() as u64,
            action: ferroan_diag::Action::Delay,
            route: "udp",
            agent_id: Some(&agent),
        });
    }

    /// Cut the head list's next block and encode it, leaving the rows where they
    /// are so the caller drains them only once the block has gone.
    ///
    /// The block is built exactly as `LLClientView.cs` 11963-11980 builds it and
    /// in the pin's field order; the two comments below are the pin's own two
    /// shapes for a text field, which this port reproduces and
    /// [Q661 measured in the conversion itself](../../../fixtures/alert-bytes/README.md).
    fn cut_next_member_block(&mut self) -> MemberCut {
        let Some(hold) = self.held_members.front() else {
            return MemberCut::Empty;
        };
        let rows = hold.rows.len().min(GROUP_MEMBERS_BLOCK);
        let mut reply = GroupMembersReply::default();
        reply.agent_data.agent_id = hold.agent_id;
        reply.group_data.group_id = hold.group;
        reply.group_data.request_id = hold.request_id;
        reply.group_data.member_count = hold.total;
        for member in hold.rows.iter().take(rows) {
            reply.member_data.push(group_members_reply::MemberData {
                agent_id: member.agent_id,
                contribution: member.contribution,
                // `Util.StringToBytes256(m.OnlineStatus)` (11977), with no null
                // test: the span of a null string is the empty span.
                online_status: string_to_bytes(&member.online_status, 255),
                agent_powers: member.agent_powers,
                // `m.Title == null ? [] : Util.StringToBytes256(m.Title)`
                // (11979): the null arm and the empty arm are the same bytes.
                title: string_to_bytes(&member.title, 255),
                is_owner: member.is_owner,
            });
        }
        match encode_payload(&reply) {
            Ok(payloads) => MemberCut::Block(MemberBlock { payloads, rows }),
            // `encode_payload` reports every refusal it can make through one of
            // these two — `TooLarge` from the datagram check, `Split` from the
            // splitter — and both have written their own readout before they
            // arrive, so the block is cut past and the list goes on. The pin
            // loses nothing here because the pin splits and enqueues every
            // datagram it makes; a block past both bounds is past what any
            // circuit carries.
            Err(_) => MemberCut::Lost(rows),
        }
    }

    /// The world-map replies the region's worker finished. `SendMapBlock` only
    /// queues on the Land category (`LLClientView.cs` 2209 and 2238), so each
    /// reply joins `pending_land` behind the arrival's own land packets. A
    /// name search's alert follows the blocks the way the handler sent it
    /// (MapSearchModule.cs 111-112 and 151, 156-160): `SendAlertMessage` and
    /// `SendAgentAlertMessage` both write on the Task category
    /// (`LLClientView.cs` 3186-3192 and 3232-3243), so each joins
    /// `pending_task`.
    ///
    /// Both buckets are bounded and this is the third writer of the land one.
    /// The pin bounds neither: `EnqueueOutgoing` appends to an unbounded
    /// `DoubleLocklessQueue<OutgoingPacket>` (`LLUDPClient.cs` 156, 513-528)
    /// and `DequeueOutgoing` spends the category's token bucket on whatever is
    /// already queued there (546-580), so a stall only slows the drain while
    /// the viewer's map searches keep queueing. Two checks therefore stand
    /// between the channel and `pending_land`, and they are the two
    /// `take_terrain_patches` makes for the frame's own terrain: the ack gate
    /// `drain_land` sends on, so a stalled drain consumes nothing and the
    /// replies stay in a channel that is bounded at `REPLY_DEPTH` and reports
    /// `region.map-block-replies` when it is full; and the room the bucket has
    /// under the reliable window, read again for every reply (Q884).
    ///
    /// The second check holds rather than refuses, because one request's
    /// replies outnumber the window on their own. `GetAndSendBlocksInternal`
    /// calls `SendMapBlock` every ten regions and once more for the last
    /// partial batch (`WorldMapModule.cs` 1095-1105), so a 51 × 51 rectangle of
    /// 2,601 regions is 261 replies against 256 datagrams of window with the
    /// bucket and the unacked set both empty. A refusal there dropped the last
    /// 41 regions and the acknowledgement that later freed the room freed it
    /// for nothing, which is the loss the review measured. The tail now waits in
    /// [`State::held_map`] and leaves as the slots come back, and the pass takes
    /// no second set past a held one so no request's replies are passed by
    /// another's — the order `WorldMapModule.cs` wrote them in is the order the
    /// viewer reads.
    async fn drain_map_blocks(&mut self) -> Result<(), CircuitError> {
        // Past the stall nothing leaves, so taking the replies now would only
        // grow a queue nothing drains and hold back the replies a draining
        // bucket would have carried.
        if self.unacked.len() > ACK_STALL {
            return Ok(());
        }
        loop {
            // The set the last pass could not carry whole is finished first. The
            // channel is what waits for the sets behind it, bounded at
            // `REPLY_DEPTH` and reporting `region.map-block-replies` when it is
            // full, exactly as the ack gate leaves it.
            if self.held_map.is_none() {
                let Some(map_blocks) = self.map_blocks.as_mut() else {
                    break;
                };
                let Some(Replies {
                    agent,
                    messages,
                    alerts,
                }) = map_blocks.next_set()
                else {
                    break;
                };
                self.held_map = Some(HeldMap {
                    agent,
                    messages: messages.into(),
                    alerts,
                    reported: false,
                });
            }
            if !self.admit_map_reply()? {
                break;
            }
        }
        Ok(())
    }

    /// Admit one map reply from the hold onto the land bucket, and the set's
    /// alerts once its last reply has gone. `Ok(false)` says the hold still
    /// holds replies the bucket cannot carry, so the pass stops and the alerts
    /// wait with them.
    fn admit_map_reply(&mut self) -> Result<bool, CircuitError> {
        let Some(message) = self
            .held_map
            .as_mut()
            .and_then(|held| held.messages.pop_front())
        else {
            // Every reply of the set has gone, so the alerts follow it the way
            // `MapSearchModule` wrote them after the blocks (111-112 and 151,
            // 156-160). The hold is taken before they are admitted, so an
            // alert this pass refuses leaves nothing held behind it.
            let Some(HeldMap { agent, alerts, .. }) = self.held_map.take() else {
                return Ok(true);
            };
            for alert in alerts {
                // The same builders the other alert senders use, so the text
                // field's byte rule — the recording at
                // `fixtures/alert-bytes/str2bytes.txt` — is written once. An
                // alert message the pin splits joins the task bucket as one
                // entry per datagram.
                let payloads = match alert {
                    MapSearchAlert::ShortName => encode_payload(&alert_message(SHORT_NAME_ALERT))?,
                    MapSearchAlert::NoMatches => {
                        encode_payload(&agent_alert(agent, NO_MATCHES_ALERT, true))?
                    }
                };
                // The outbox is one bound for every writer of this queue and
                // not only for the reply paths `admits_whole` gates. This is
                // the last writer that can push past `MAX_TASK_OUTBOX` on its
                // own: the entity and avatar paths take the reliable window's
                // remaining room and so cannot exceed it, while the name queue
                // behind this alert is bounded by `udp.map-name-queue` and not
                // by the outbox at all. The alert is refused whole with the
                // readout the replies get, and the search behind it keeps its
                // own (`udp.map-name-queue`, Q884).
                if self.pending_task.len() + payloads.0.len() > MAX_TASK_OUTBOX {
                    self.refuse_whole_message(OutboxBound::Depth);
                    continue;
                }
                self.pending_task.extend(payloads);
            }
            return Ok(true);
        };
        // One reliable datagram per reply, admitted against the room the bucket
        // has left rather than against a count of replies: `REPLY_DEPTH` bounds
        // the channel and not the datagrams, and the worker packs a request's
        // blocks into as many replies as `Packet.MTU` needs.
        let payloads = encode_payload(&message)?;
        if payloads.0.len() > self.land_room() {
            // The reply goes back to the head of the set and the whole tail
            // waits, a message leaving whole or not at all being the rule
            // `held_avatar` already follows for a split reply. One episode and
            // not a report per frame the tail stays held.
            if let Some(held) = self.held_map.as_mut() {
                held.messages.push_front(message);
                if !held.reported {
                    held.reported = true;
                    let agent = held.agent.to_string();
                    ferroan_diag::hit(&ferroan_diag::Hit {
                        id: UDP_MAP_HOLD,
                        kind: Kind::Soft,
                        configured: 1,
                        observed: 1,
                        action: ferroan_diag::Action::Delay,
                        route: "udp",
                        agent_id: Some(&agent),
                    });
                }
            }
            return Ok(false);
        }
        self.pending_land.extend(payloads);
        Ok(true)
    }

    async fn drain_hop(&mut self, sock: &impl DatagramIo) -> Result<(), CircuitError> {
        let mut commands = Vec::new();
        if let Some(rx) = self.hop_rx.as_mut() {
            while let Ok(command) = rx.try_recv() {
                commands.push(command);
            }
        }
        for command in commands {
            self.apply_hop(sock, command).await?;
        }
        Ok(())
    }

    fn note_slot_transit(&self, transit: bool) {
        if let Some(slot) = &self.return_slot {
            slot.note_transit(transit);
        }
    }

    async fn apply_hop(
        &mut self,
        sock: &impl DatagramIo,
        command: HopCommand,
    ) -> Result<(), CircuitError> {
        match command {
            HopCommand::Settle => {
                self.in_transit = false;
                // The presence word comes down with it, the pin's settle writing
                // `IsInTransit = false` at 1103 and leaving `IsInLocalTransit`
                // where the raise put it (Q762).
                self.presence_in_transit = false;
                self.note_slot_transit(false);
                // The frame hears the clear as it hears the raise. This is the
                // one clear path and it covers a failure too: `SettleOnDrop`
                // sends this settle when the hop task ends without reaching its
                // own clear, which is what a transfer that answered
                // `teleport_failed` does, so an avatar that sends nothing further
                // is not left marked (`EntityTransferModule.cs` 1103).
                if self.hop_agent != Uuid::nil() {
                    // The local word is the raise's and not a fresh read, because
                    // the pin's settle paths write `IsInTransit = false` and leave
                    // `IsInLocalTransit` where `DoTeleportInternal` put it
                    // (1103-1494). It is only ever read while `IsInTransit` holds
                    // (`BunchOfCaps.cs` 2188), so the two agree on every guard.
                    //
                    // A hop that failed before the pinned transition never
                    // published a raise, and the clear it posts here is the
                    // no-op it is: the presence holds the same two words, since
                    // `in_local_transit` is written only by a raise and the
                    // presence's own copy was cleared by the raise it follows
                    // (Q762).
                    self.forward_transit(self.hop_agent, false, self.in_local_transit);
                }
                Ok(())
            }
            HopCommand::Start {
                flags,
                local_transit,
                done,
            } => {
                // The presence pair, published at the pinned transition and ahead
                // of the start packet, which is the order
                // `EntityTransferModule.cs` 1006-1007 and 1015 give it. The
                // circuit's own mark went up on the request and is not raised
                // again here. The frame hears this and not the viewer's next
                // movement update: a viewer that stops moving sends none, and the
                // window between this line and the settle is exactly where
                // `osLocalTeleportAgent`'s guard at `LSLSystemAPI.cs` 13127 has
                // to read the word (Q511c).
                self.in_local_transit = local_transit;
                // Held beside it, because a movement update this circuit drains
                // from its hold carries this word onto the presence and not the
                // circuit's wider mark (Q762).
                self.presence_in_transit = true;
                self.forward_transit(self.hop_agent, true, self.in_local_transit);
                let sent = self
                    .send_reliable(sock, &teleport::start_packet(flags))
                    .await?;
                let _ = done.send(sent);
                Ok(())
            }
            HopCommand::Failed { reason, done } => {
                let sent = self
                    .send_reliable(sock, &teleport::failed_packet(self.hop_agent, &reason))
                    .await?;
                let _ = done.send(sent);
                Ok(())
            }
            HopCommand::Map { message, done } => {
                // `SendMapBlock` only queues on the land category, so this is
                // the land bucket's fourth writer and the same bound covers it
                // as covers `drain_map_blocks`: a reply the bucket cannot carry
                // is refused with `udp.land-admission` and the region code is
                // told it did not queue, which is what `done` already reports
                // for a circuit with no peer (Q884).
                let mut queued = self.peer.is_some();
                if queued {
                    let payloads = encode_payload(&message)?;
                    if payloads.0.len() > self.land_room() {
                        self.refuse_land_message();
                        queued = false;
                    } else {
                        self.pending_land.extend(payloads);
                    }
                }
                let _ = done.send(queued);
                Ok(())
            }
            HopCommand::Leave { done } => {
                self.leave = true;
                let _ = done.send(true);
                Ok(())
            }
        }
    }

    /// The child update arrived. The region marks root, then this circuit sends
    /// the arrival at the update's position.
    async fn finish_return(
        &mut self,
        agent: Uuid,
        pose: crate::return_hop::ReturnPose,
    ) -> Result<(), CircuitError> {
        if pose.origin.is_nil() {
            self.return_started = false;
            return Ok(());
        }
        self.arrival.look_at = pose.look_at;
        // A full inbound queue does not stop the return. The arrival packet
        // reads the frame. This token carries the position the frame stored,
        // or the mailbox position when the frame did not accept the post.
        let mailbox = pose.position;
        // The crossing's own group restore, read before the pose moves into the
        // post. `ScenePresence.cs` 5466-5472 writes the transferred group onto
        // the presence when a crossing carried one and the client is a member of
        // it, and the pin runs it *after* the constructor's
        // `RefreshGroupMembership` (1253), so of the two writes the later wins.
        // This circuit lands the restore first and the arrival second, so the
        // arrival must not post the initialize it carries over the transferred
        // group (Q762).
        let restored = pose.active_group;
        let completed = self.complete_scene(agent, pose).await;
        // Only a restore that landed settles the word, and then for good. A
        // return whose post was refused restored nothing, leaves the presence's
        // own word where it was and so still owes the initialize; one whose
        // restore landed has run the pin's later write at 5468, and the
        // constructor that ran `RefreshGroupMembership` at 1253 is not run again
        // on a presence that already exists, so no arrival after this one posts
        // the group [`Self::arrival`] sampled when the circuit opened (Q762).
        //
        // The held write goes with it. `complete_scene` put the restored group
        // onto the presence through the frame's own request, while a cache write
        // the inbound queue refused stands in [`Self::pending_active_group`]
        // until a later [`Self::flush_motion`] retries it — and that retry would
        // land *after* this restore and put the cache back on the group the agent
        // left behind, which the pin cannot do: its write at 5468 is inline on
        // the frame's thread and no queue stands behind it. Everything holding
        // here was posted before this restore, so all of it is older and all of
        // it goes; a write posted after it is a later group change and keeps its
        // retry, which is what
        // `a_refused_active_group_cache_write_is_held_and_retried` measures.
        if completed.is_ok() && restored.is_some() {
            self.active_group_resolved = true;
            self.pending_active_group = None;
        }
        let position = completed.unwrap_or(mailbox);
        self.arrival.position = position;
        let Some(slot) = self.return_slot.clone() else {
            self.return_started = false;
            return Ok(());
        };
        let (completed, completion) = oneshot::channel();
        if slot
            .promote(RootArrival {
                completed,
                position,
            })
            .await
        {
            self.arrival_completion = Some(completion);
        } else {
            self.return_started = false;
        }
        Ok(())
    }

    /// A child viewer opened the circuit again from another endpoint.
    /// The authorised circuit and its caps stay; only the UDP peer moves.
    async fn retarget_child(
        &mut self,
        sock: &impl DatagramIo,
        from: SocketAddr,
        expect: &CircuitExpect,
        packet: &IncomingPacket,
    ) -> Result<bool, CircuitError> {
        if !self
            .return_slot
            .as_ref()
            .is_some_and(|slot| slot.is_child())
        {
            return Ok(false);
        }
        Self::immediate_ack(sock, from, packet.sequence).await;
        let Ok(code) = packet.decode::<UseCircuitCode>() else {
            return Ok(true);
        };
        if code.circuit_code.code != expect.circuit_code
            || !same_agent(code.circuit_code.id, code.circuit_code.session_id, expect)
        {
            return Ok(true);
        }
        self.peer = Some(from);
        // Q374a: a child re-opening the circuit from another endpoint moves the
        // published address with the peer, the way the pin's `ControllingClient`
        // follows the presence.
        if let Some(board) = &self.peers {
            self.viewer_peer_lease = Some(board.publish(expect.agent_id, from));
        }
        self.seat_bake(expect);
        self.last_received = Instant::now();
        let handshake = self
            .handshake
            .build(self.handshake.estate_owner == expect.agent_id, false);
        self.send_message(sock, from, &handshake, true).await?;
        Ok(true)
    }

    /// A full reliable window answers the hop with false and leaves the circuit up.
    async fn send_reliable<M: Msg>(
        &mut self,
        sock: &impl DatagramIo,
        message: &M,
    ) -> Result<bool, CircuitError> {
        let Some(peer) = self.peer else {
            return Ok(false);
        };
        match self.send_message(sock, peer, message, true).await {
            Ok(()) => Ok(true),
            Err(CircuitError::TooManyUnacked(_)) => Ok(false),
            Err(error) => Err(error),
        }
    }
}

/// Sends settle if the hop task ends without reaching its own clear.
struct SettleOnDrop(HopOut);

impl Drop for SettleOnDrop {
    fn drop(&mut self) {
        self.0.try_settle();
    }
}

/// The reply's slot list, read off the rows the frame holds (Q917 FIX 1).
/// Slot order, then layer order, exactly as `SendWearables` sends them.
///
/// Every writer of those rows puts each layer through
/// [`WearableLayers::add`] — the port of `AvatarWearable.Add`
/// (`AvatarWearable.cs` 151-165), which drops a zero item, keeps a repeated
/// item's first place and takes the last asset, and refuses a sixth — so a
/// stored row read through `avatar.rs` and a fold the frame made are both
/// already in that shape, and the rows are copied rather than folded a second
/// time. A slot the frame holds empty sends no row, which is how "clear this
/// slot" reaches the viewer.
fn current_slots(rows: &[WearableLayers]) -> Vec<Vec<WornLayer>> {
    rows.iter()
        .map(|layers| {
            layers
                .items()
                .iter()
                .map(|item| WornLayer {
                    item: item.item,
                    asset: item.asset,
                })
                .collect()
        })
        .collect()
}

fn wire(payload: &Payload, sequence: u32, reliable: bool, resent: bool) -> Vec<u8> {
    let mut bytes = Vec::new();
    packet::build_raw(
        &payload.bytes,
        payload.coding == Coding::Zero,
        sequence,
        reliable,
        resent,
        &[],
        &mut bytes,
    );
    if payload.coding == Coding::Preencoded {
        bytes[0] |= ferroan_protocol::PacketFlags::ZEROCODED;
    }
    bytes
}

/// [`encode_payload`] for an `ImprovedInstantMessage`, with the zero coding
/// taken off (Q625).
///
/// `LLClientView.SendInstantMessage` does not go through the packet pool: it
/// copies a fixed ten-byte header into a fresh UDP buffer and writes the body
/// after it (`LLClientView.cs` 1176-1179). That header is
/// `{ MSG_RELIABLE, 0, 0, 0, 0, 0, 0xff, 0xff, 0, 254 }` and its own comment
/// reads "not doing spec zeroencode on this" (1160-1165), so the packet is
/// reliable and plain. The template marks the message `Zerocoded`, which is
/// what the packet class would do, and the captured server datagram in
/// `fixtures/trailing/improved-instant-message.bin` starts with 0x40 —
/// [`ferroan_protocol::PacketFlags::RELIABLE`] and not
/// [`ferroan_protocol::PacketFlags::ZEROCODED`].
/// `Utils.BytesToString` (`LLClientView.cs` 9133 reads the message through
/// it): the UTF-8 text with one trailing NUL dropped and an embedded one kept.
/// This is not [`ferroan_protocol::field_str`], which stops at the first NUL
/// and is what the fixed fields use, and not
/// [`ferroan_protocol::field_to_string`], which is what 9132 reads the name
/// through and the two text reads of this packet are the two the review of
/// Q625 named.
fn message_str(bytes: &[u8]) -> String {
    let bytes = bytes.strip_suffix(&[0]).unwrap_or(bytes);
    String::from_utf8_lossy(bytes).into_owned()
}

fn im_payload(
    message: &ferroan_protocol::msgs::ImprovedInstantMessage,
) -> Result<Payloads, CircuitError> {
    Ok(encode_payload(message)?.set_coding(Coding::Plain))
}

/// The datagrams one message becomes on the send path (Q884).
///
/// The split decision is taken once here, as `LLUDPServer.SendPacket` takes it
/// once for every packet the region sends, so no sender has to know whether the
/// pin will split: a message over the trigger answers one payload per datagram
/// and each is counted on its own by the circuit's window, throttle and resend
/// accounting ([`Payloads`]). A message under the trigger answers one payload
/// whose bytes are what [`Msg::encode_body`] writes, so nothing that leaves the
/// circuit whole today changes here.
///
/// A message that does not become datagrams reports its own limit id before the
/// circuit drops it: [`split::SplitError::ListTooLong`] through
/// [`UDP_COUNT_BYTE`] and [`split::SplitError::PrefixTooLarge`] through
/// [`UDP_SPLIT_PREFIX`] ([`split_refusal`]). A datagram over [`MAX_DATAGRAM`]
/// reports [`UDP_DATAGRAM`] and drops the message. Both refusals are values the
/// caller acts on: [`Self::take_avatar_packets`] drops the message and carries
/// on with the batch it took from the feed, so a refusal costs that message and
/// not the circuit or the updates behind it (Q884).
fn encode_payload<M: Msg>(message: &M) -> Result<Payloads, CircuitError> {
    let datagrams = message.split_datagrams().map_err(split_refusal)?;
    let mut payloads = Vec::with_capacity(datagrams.len());
    for bytes in datagrams {
        if bytes.len() + packet::HEADER_SIZE > MAX_DATAGRAM {
            ferroan_diag::refuse(
                UDP_DATAGRAM,
                Kind::Hard,
                MAX_DATAGRAM as u64,
                (bytes.len() + packet::HEADER_SIZE) as u64,
                "udp",
            );
            return Err(CircuitError::TooLarge);
        }
        payloads.push(Payload {
            bytes,
            coding: if M::ZEROCODED {
                Coding::Zero
            } else {
                Coding::Plain
            },
            reliable: true,
        });
    }
    Ok(Payloads(payloads))
}

/// Reports a message that does not split through the limit id of the split
/// refusal before the circuit drops it (Q884).
fn split_refusal(error: split::SplitError) -> CircuitError {
    match &error {
        split::SplitError::ListTooLong { count, .. } => ferroan_diag::refuse(
            UDP_COUNT_BYTE,
            Kind::Hard,
            split::COUNT_MAX as u64,
            *count as u64,
            "udp",
        ),
        split::SplitError::PrefixTooLarge { fixed } => ferroan_diag::refuse(
            UDP_SPLIT_PREFIX,
            Kind::Hard,
            split::PACKET_MTU as u64,
            *fixed as u64,
            "udp",
        ),
        // The budget was spent and blocks were left, so the reported value is
        // the budget itself: the error carries the bound it ran into, not a
        // count of what the message would have needed, and inventing one here
        // would put a number in the readout no measurement made.
        split::SplitError::TooManyDatagrams { max } => ferroan_diag::refuse(
            UDP_SPLIT_DATAGRAMS,
            Kind::Hard,
            *max as u64,
            *max as u64,
            "udp",
        ),
        split::SplitError::SectionTooLong { count, max } => ferroan_diag::refuse(
            UDP_SPLIT_SECTION,
            Kind::Hard,
            *max as u64,
            *count as u64,
            "udp",
        ),
    };
    CircuitError::Split(error)
}

fn rez_request(message: &ObjectAdd) -> AddedPrim {
    let data = &message.object_data;
    AddedPrim {
        group: message.agent_data.group_id,
        pcode: data.p_code,
        state: data.state,
        path_curve: data.path_curve,
        profile_curve: data.profile_curve,
        path_begin: data.path_begin,
        path_end: data.path_end,
        path_scale_x: data.path_scale_x,
        path_scale_y: data.path_scale_y,
        path_shear_x: data.path_shear_x,
        path_shear_y: data.path_shear_y,
        path_twist: data.path_twist,
        path_twist_begin: data.path_twist_begin,
        path_radius_offset: data.path_radius_offset,
        path_taper_x: data.path_taper_x,
        path_taper_y: data.path_taper_y,
        path_revolutions: data.path_revolutions,
        path_skew: data.path_skew,
        profile_begin: data.profile_begin,
        profile_end: data.profile_end,
        profile_hollow: data.profile_hollow,
        ray_start: data.ray_start.to_array(),
        ray_end: data.ray_end.to_array(),
        ray_target: data.ray_target_id,
        ray_end_is_intersection: data.ray_end_is_intersection,
        scale: data.scale.to_array(),
        rotation: data.rotation.to_array(),
        add_flags: data.add_flags,
    }
}

/// The `parcel.update-text` bound (docs/LIMITS.md): the bytes one `Variable`
/// string field of a `ParcelPropertiesUpdate` may carry. The pin bounds none;
/// it stores whatever a reliable packet holds. The first field over the bound
/// refuses the whole update, reported through `ferroan_diag`.
/// The template gives the packet's four text fields a one-byte length
/// (`Variable 1` in message_template.msg), so a decoded string can never
/// exceed 255 bytes and the pin stores at most that. The check is a backstop
/// at the copy site: if a template move widens a field, the update reports
/// `parcel.update-text` instead of growing the parcel past the headroom
/// `parcel.text` keeps (docs/LIMITS.md).
const PARCEL_UPDATE_TEXT_MAX: usize = 255;

fn update_text_within_bounds(bytes: &[u8], field: &'static str) -> bool {
    if bytes.len() > PARCEL_UPDATE_TEXT_MAX {
        ferroan_diag::refuse(
            ferroan_diag::PARCEL_UPDATE_TEXT,
            Kind::Hard,
            PARCEL_UPDATE_TEXT_MAX as u64,
            bytes.len() as u64,
            field,
        );
        return false;
    }
    true
}

/// The args `LLClientView.HandleParcelPropertiesUpdate` (10908-10930) builds
/// from the packet: every field is always set from it, the media details and
/// the avatar settings are not in the packet so they stay at their defaults
/// and the flag stays true. The packet's `Flags` field is not read by the
/// handler (docs/found/Q647.md).
fn parcel_update_args(
    data: &ferroan_protocol::msgs::parcel_properties_update::ParcelData,
) -> ferroan_scene::parcels::edit::LandUpdateArgs {
    ferroan_scene::parcels::edit::LandUpdateArgs {
        auth_buyer: data.auth_buyer_id,
        category: data.category,
        desc: field_str(&data.desc),
        group: data.group_id,
        landing_type: data.landing_type,
        media_auto_scale: data.media_auto_scale,
        media_id: data.media_id,
        media_url: field_str(&data.media_url),
        music_url: field_str(&data.music_url),
        name: field_str(&data.name),
        parcel_flags: data.parcel_flags,
        pass_hours: data.pass_hours,
        pass_price: data.pass_price,
        sale_price: data.sale_price,
        snapshot: data.snapshot_id,
        user_location: data.user_location.to_array(),
        user_look_at: data.user_look_at.to_array(),
        without_media_details: true,
        ..Default::default()
    }
}

fn same_agent(agent_id: Uuid, session_id: Uuid, expect: &CircuitExpect) -> bool {
    agent_id == expect.agent_id && session_id == expect.session_id
}

/// One bound of a `ParcelDivide` or `ParcelJoin` selection, as
/// `HandleParcelDivide` (`LLClientView.cs` 10886-10889) and
/// `HandleParcelJoin` (10895-10898) round it: `(int)MathF.Round(value)`,
/// with the divide's East riding `Math.Round` over a double, which answers
/// the same integer for an `f32` input. `MathF.Round` is midpoint to even
/// and the cast saturates, so a NaN bound answers 0 and an infinity an `i32`
/// limit — the same two facts `ferroan-scene`'s `round_half_to_even` records
/// for `ParcelPropertiesRequest`. A selection the region does not hold is
/// refused at the scene — the divide's pre-walk bound or the join's sample
/// walk — where the pin's `GetLandObject` throws.
fn divide_bound(value: f32) -> i32 {
    value.round_ties_even() as i32
}
fn valid_packet_ids(packet: &IncomingPacket, expect: &CircuitExpect) -> bool {
    // NeedValidateIDs is every template message whose AgentData block carries
    // both ids. A short body cannot hold them and is dropped before ACKs.
    let Some(check) = ferroan_protocol::id_check(packet.id) else {
        return true;
    };
    let (Some(agent), Some(session)) = (
        uuid_at(&packet.body, check.agent),
        uuid_at(&packet.body, check.session),
    ) else {
        return false;
    };
    same_agent(agent, session, expect)
}

fn uuid_at(body: &[u8], offset: usize) -> Option<Uuid> {
    let bytes = body.get(offset..offset + 16)?;
    let mut raw = [0u8; 16];
    raw.copy_from_slice(bytes);
    Some(Uuid::from_bytes(raw))
}
/// Remembered UseCircuitCode datagrams for logins that have not started serving.
/// One slot per source address for 40 ordinary roots and the 21 staff bypass places.
pub const PENDING_LOGINS: usize = 61;
/// Datagrams kept for one pending login. Pin8's queue is unbounded.
const PENDING_BURST_CAP: usize = 32;
/// `LLUDPServer.PacketReceived` stores the pending queue with a 60 second expiry.
const PENDING_LOGIN_TTL: Duration = Duration::from_secs(60);
const INBOX_CAP: usize = 128;
/// Refused `AgentAnimation` posts kept on one circuit. C# `packetInbox` is
/// unbounded. One viewer sends a short burst of starts and stops; the
/// circuit inbox holds 128 datagrams of every kind, so 64 covers that burst
/// while `region.scene-inbound` stays full.
const INBOUND_RETRY_CAP: usize = 64;

struct Datagram {
    from: SocketAddr,
    bytes: Vec<u8>,
}

/// Packets from one source that arrived before its serve was registered.
/// The first is `UseCircuitCode`. Later ones are the viewer's login burst
/// (`CompleteAgentMovement`, `AgentThrottle`), which Pin8 keeps in
/// `m_pendingCache` and replays once the client exists.
struct PendingLogin {
    from: SocketAddr,
    /// When this `UseCircuitCode` was stored. A resend does not refresh it.
    seen: Instant,
    packets: VecDeque<Vec<u8>>,
}

struct Inbox {
    queue: Mutex<VecDeque<Datagram>>,
    notify: Notify,
}

impl Inbox {
    fn new() -> Self {
        Self {
            queue: Mutex::new(VecDeque::new()),
            notify: Notify::new(),
        }
    }

    fn push(&self, datagram: Datagram) {
        let mut queue = self
            .queue
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if queue.len() >= INBOX_CAP {
            ferroan_diag::refuse(
                UDP_CIRCUIT_INBOX,
                Kind::Hard,
                INBOX_CAP as u64,
                (queue.len() + 1) as u64,
                "udp",
            );
            return;
        }
        queue.push_back(datagram);
        self.notify.notify_one();
    }

    fn pop(&self) -> Option<Datagram> {
        self.queue
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .pop_front()
    }
}

struct UnboundServe {
    id: u64,
    expect: CircuitExpect,
    inbox: Arc<Inbox>,
}

/// A circuit code accepted before its lookups. The pending `UseCircuitCode`
/// for this login stays past the 60 second cache until the login is served
/// or `until`, when the connect wait has one.
#[derive(Clone, Copy)]
struct ReservedLogin {
    id: u64,
    expect: CircuitExpect,
    until: Option<Instant>,
}

struct Fan {
    bound: HashMap<SocketAddr, u64>,
    senders: HashMap<u64, Arc<Inbox>>,
    unbound: VecDeque<UnboundServe>,
    pending: VecDeque<PendingLogin>,
    reserved: Vec<ReservedLogin>,
}

struct SharedUdp {
    socket: CountingSocket,
    fan: Mutex<Fan>,
}

struct PublishedThrottle {
    generation: u64,
    share: ThrottleShare,
}

/// Category trees the simulation service can pack and scale while a circuit runs.
struct ThrottleBoard {
    slots: Mutex<HashMap<Uuid, PublishedThrottle>>,
    generation: AtomicU64,
}

impl ThrottleBoard {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            slots: Mutex::new(HashMap::new()),
            generation: AtomicU64::new(1),
        })
    }

    fn publish(self: &Arc<Self>, agent: Uuid, share: ThrottleShare) -> ThrottleLease {
        let generation = self.generation.fetch_add(1, Ordering::Relaxed);
        self.slots
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(agent, PublishedThrottle { generation, share });
        ThrottleLease {
            board: Arc::clone(self),
            agent,
            generation,
        }
    }

    /// Publish `share`, after applying a stored child `AgentData` blob at factor 1.
    ///
    /// The apply happens before the tree is visible and before the serve reads
    /// a viewer `AgentThrottle`. `CopyFrom` does this once the presence exists
    /// (`ScenePresence.cs` 5332–5333, after `Scene.cs` 4805–4809).
    fn publish_applying(
        self: &Arc<Self>,
        agent: Uuid,
        share: ThrottleShare,
        slot: Option<&crate::return_hop::ReturnSlot>,
    ) -> ThrottleLease {
        if let Some(blob) = slot.and_then(crate::return_hop::ReturnSlot::child_throttles) {
            share.set_throttles(&blob, 1.0);
        }
        self.publish(agent, share)
    }

    fn share(&self, agent: Uuid) -> Option<ThrottleShare> {
        self.slots
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(&agent)
            .map(|slot| slot.share.clone())
    }
}

/// Removes this generation's published tree when the circuit, or the test, ends.
pub struct ThrottleLease {
    board: Arc<ThrottleBoard>,
    agent: Uuid,
    generation: u64,
}

impl Drop for ThrottleLease {
    fn drop(&mut self) {
        let mut slots = self
            .board
            .slots
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if slots
            .get(&self.agent)
            .is_some_and(|slot| slot.generation == self.generation)
        {
            slots.remove(&self.agent);
        }
    }
}

struct PublishedPeer {
    generation: u64,
    address: SocketAddr,
}

/// The viewer's circuit address the region can read back, keyed by the agent the
/// circuit serves (Q374a). The pin's `IsFromOwnersViewerInRegion` reads the
/// owner viewer's own address off `ControllingClient.RemoteEndPoint.Address`
/// (`LSLSystemAPI.cs` 15387); Ferroan's circuit keeps that peer in its private
/// `State`, so this board is the per-agent lookup beside it, published when
/// `UseCircuitCode` opens the peer and again when a child re-opens it from
/// another endpoint, and read from outside the crate through
/// [`ViewerAddresses`]. It mirrors [`ThrottleBoard`]: the lease removes this
/// generation's entry when the serve ends, so a logout clears the address the
/// way the pin's `ControllingClient` goes null with the presence, and a re-login
/// that overlaps an ending serve cannot have the older lease drop the newer
/// entry.
struct ViewerPeerBoard {
    slots: Mutex<HashMap<Uuid, PublishedPeer>>,
    generation: AtomicU64,
}

impl ViewerPeerBoard {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            slots: Mutex::new(HashMap::new()),
            generation: AtomicU64::new(1),
        })
    }

    /// Record `address` for `agent` and return the lease that removes it when
    /// the serve ends. A later publish for the same agent replaces the entry and
    /// its generation, so the earlier lease leaves the newer one in place.
    fn publish(self: &Arc<Self>, agent: Uuid, address: SocketAddr) -> ViewerPeerLease {
        let generation = self.generation.fetch_add(1, Ordering::Relaxed);
        let published = PublishedPeer {
            generation,
            address,
        };
        self.slots
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(agent, published);
        ViewerPeerLease {
            board: Arc::clone(self),
            agent,
            generation,
        }
    }

    fn address(&self, agent: Uuid) -> Option<SocketAddr> {
        self.slots
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(&agent)
            .map(|slot| slot.address)
    }
}

/// The region's read of one circuit's viewer addresses (Q374a). It holds the
/// board and nothing that points back at the server, which is the whole reason
/// it exists as a type of its own: the login-scene closure the region installs
/// is stored on `CircuitInner`, so a closure capturing a [`CircuitServer`]
/// would keep the `Arc<CircuitInner>` alive through its own field and neither
/// the reader abort nor the map stop in `Drop for CircuitInner` would ever run.
/// See [`CircuitServer::viewer_addresses`].
pub struct ViewerAddresses(Arc<ViewerPeerBoard>);

impl ViewerAddresses {
    /// The address `agent`'s circuit was reached from, or `None` while that
    /// viewer has no peer yet or its serve has ended. The value is the UDP peer
    /// and nothing else: no packet field, header or script argument feeds it.
    pub fn address(&self, agent: Uuid) -> Option<SocketAddr> {
        self.0.address(agent)
    }
}

/// Removes this generation's published address when the circuit, or the test, ends.
struct ViewerPeerLease {
    board: Arc<ViewerPeerBoard>,
    agent: Uuid,
    generation: u64,
}

impl Drop for ViewerPeerLease {
    fn drop(&mut self) {
        let mut slots = self
            .board
            .slots
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if slots
            .get(&self.agent)
            .is_some_and(|slot| slot.generation == self.generation)
        {
            slots.remove(&self.agent);
        }
    }
}

struct CircuitInner {
    shared: Arc<SharedUdp>,
    handshake: Mutex<HandshakeConfig>,
    timing: Mutex<CircuitTiming>,
    reader: Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// The region's packet liveness task (`packet_liveness`), started when the
    /// frame health is attached and aborted with the server, as the reader is.
    liveness: Mutex<Option<tokio::task::JoinHandle<()>>>,
    next_id: AtomicU64,
    /// One parent bucket for every circuit on this listener.
    scene_throttle: Mutex<Arc<SceneThrottle>>,
    /// Live category trees, keyed by the agent the circuit is serving.
    throttles: Arc<ThrottleBoard>,
    /// The viewer circuit addresses the region reads back per agent (Q374a),
    /// published on `UseCircuitCode` and cleared when the serve ends.
    peers: Arc<ViewerPeerBoard>,
    /// Shared by every serve on this socket. Empty until [`CircuitServer::enable_chat`].
    chat: Mutex<Option<RegionChat>>,
    /// Login metadata awaiting its serve. It cannot receive chat.
    waiting_chat: Mutex<HashMap<Uuid, (RegionChat, String)>>,
    /// Login posts its landed pose here and reads that record back.
    login_scene: Mutex<Option<LoginScene>>,
    outfit: Mutex<OutfitWindow>,
    /// Name lookups for `UUIDNameRequest`. Empty until the region installs its cache.
    names: Mutex<Option<RegionNames>>,
    /// World-map blocks for `MapBlockRequest`. Empty until the region installs it.
    world_map: Mutex<Option<WorldMap>>,
    /// Whether the region has a groups module registered: the 207 deed packet
    /// is dropped without one. The region installs it at startup; false until
    /// then, as an unregistered module is.
    groups_module: AtomicBool,
    /// Whether the region loaded `PresenceModule`, which registers
    /// `requestonlinenotification`. True until the region installs
    /// `Setup_PresenceModule = disabled`, as the pin's stock region is.
    presence_module: AtomicBool,
    /// The region's caps registry, holding every served agent's event queue.
    /// Empty until the region installs it; a circuit without one sends the
    /// membership rows as the 389, the pin's path for a null `IEventQueue`
    /// (`LLClientView.cs` 4221-4228).
    caps: Mutex<Option<CapsRegistry>>,
    /// Seats for server-initiated teleports (Q482c), one per served agent.
    /// Empty until the region installs its hub together with the home source.
    teleport_hub: Mutex<Option<ServerTeleportHub>>,
    /// The region's home read for `ServerTeleport::Home`. Empty with the hub.
    home_source: Mutex<Option<Arc<dyn HomeSource>>>,
    /// The region's region-by-name read for `ServerTeleport::RegionName`
    /// (Q511). Empty with the hub.
    name_source: Mutex<Option<Arc<dyn TeleportNameSource>>>,
    /// The region's region-by-uuid read for `ServerTeleport::Landmark`
    /// (Q482e). Empty with the hub.
    landmark_source: Mutex<Option<Arc<dyn LandmarkRegionSource>>>,
    /// The region's landmark-asset read for a `TeleportLandmarkRequest`
    /// (Q916). Empty with the hub.
    landmark_asset_source: Mutex<Option<Arc<dyn LandmarkAssetSource>>>,
    /// The region's region-handle read for a `RegionHandleRequest` (Q916).
    /// Empty with the hub.
    region_handle_source: Mutex<Option<Arc<dyn RegionHandleSource>>>,
}

impl Drop for CircuitInner {
    fn drop(&mut self) {
        // Both tasks the server owns, and the reader is the only other one:
        // the serves run on the caller's task and the world-map workers stop
        // with the map installed through this server.
        for slot in [&self.reader, &self.liveness] {
            if let Some(task) = slot
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .take()
            {
                task.abort();
            }
        }
        // Q819: the installed map's workers end with the circuit, the way the
        // pin's map thread ends with the scene — `WorldMapModule.RemoveRegion`
        // (`WorldMapModule.cs` 187-197) calls `RemoveHandlers` (250-252), which
        // calls `StopThreads` (362-367), and `MapBlocksProcess` returns when
        // `m_threadsRunning` is clear (993-1004). Dropping the map does not end
        // them: both workers hold the shared state the stop sender lives in, so
        // without this every restart leaves them and their grid clients running
        // for the life of the process.
        if let Some(world) = self
            .world_map
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()
        {
            world.stop();
        }
    }
}

/// One viewer's packets, taken from the shared UDP socket.
struct SessionSock {
    shared: Arc<SharedUdp>,
    id: u64,
    inbox: Arc<Inbox>,
}

impl SessionSock {
    fn copy_in(&self, buf: &mut [u8]) -> io::Result<Option<(usize, SocketAddr)>> {
        let Some(datagram) = self.inbox.pop() else {
            return Ok(None);
        };
        if datagram.bytes.len() > buf.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "datagram exceeds the receive buffer",
            ));
        }
        buf[..datagram.bytes.len()].copy_from_slice(&datagram.bytes);
        Ok(Some((datagram.bytes.len(), datagram.from)))
    }
}

impl Drop for SessionSock {
    fn drop(&mut self) {
        let mut fan = self
            .shared
            .fan
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        fan.bound.retain(|_, id| *id != self.id);
        fan.senders.remove(&self.id);
        fan.unbound.retain(|waiter| waiter.id != self.id);
    }
}

impl DatagramIo for SessionSock {
    async fn recv_from(&self, buf: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
        loop {
            if let Some(datagram) = self.copy_in(buf)? {
                return Ok(datagram);
            }
            self.inbox.notify.notified().await;
        }
    }

    fn try_recv_from(&self, buf: &mut [u8]) -> io::Result<Option<(usize, SocketAddr)>> {
        self.copy_in(buf)
    }

    async fn send_to(&self, buf: &[u8], to: SocketAddr) -> io::Result<usize> {
        self.shared.socket.send_to(buf, to).await
    }
}

fn use_circuit(bytes: &[u8]) -> Option<IncomingPacket> {
    let packet = packet::parse_packet(bytes).ok()?;
    (packet.id == UseCircuitCode::ID).then_some(packet)
}

fn expect_matches(packet: &IncomingPacket, expect: &CircuitExpect) -> bool {
    let Ok(code) = packet.decode::<UseCircuitCode>() else {
        return false;
    };
    code.circuit_code.code == expect.circuit_code
        && same_agent(code.circuit_code.id, code.circuit_code.session_id, expect)
}

fn datagram_matches(bytes: &[u8], expect: &CircuitExpect) -> bool {
    use_circuit(bytes).is_some_and(|packet| expect_matches(&packet, expect))
}

/// Same circuit code, agent and session. A resend may carry a new sequence.
fn login_matches(packet: &IncomingPacket, stored: &[u8]) -> bool {
    let Ok(next) = packet.decode::<UseCircuitCode>() else {
        return false;
    };
    let Some(stored) = use_circuit(stored) else {
        return false;
    };
    let Ok(first) = stored.decode::<UseCircuitCode>() else {
        return false;
    };
    next.circuit_code.code == first.circuit_code.code
        && next.circuit_code.id == first.circuit_code.id
        && next.circuit_code.session_id == first.circuit_code.session_id
}

fn reservation_holds(item: &ReservedLogin, packet: &IncomingPacket, now: Instant) -> bool {
    item.until.is_none_or(|until| now < until) && expect_matches(packet, &item.expect)
}

fn pending_is_reserved(login: &PendingLogin, reserved: &[ReservedLogin], now: Instant) -> bool {
    let Some(bytes) = login.packets.front() else {
        return false;
    };
    let Some(packet) = use_circuit(bytes) else {
        return false;
    };
    reserved
        .iter()
        .any(|item| reservation_holds(item, &packet, now))
}

/// Drop pending logins older than 60 seconds. A code reserved at accept stays
/// until that login is served or its connect deadline passes.
fn expire_pending(fan: &mut Fan, now: Instant) {
    let reserved = fan.reserved.clone();
    fan.pending.retain(|login| {
        now.saturating_duration_since(login.seen) < PENDING_LOGIN_TTL
            || pending_is_reserved(login, &reserved, now)
    });
}

fn release_reservation(fan: &mut Fan, expect: &CircuitExpect) {
    fan.reserved.retain(|item| {
        item.expect.agent_id != expect.agent_id
            || item.expect.session_id != expect.session_id
            || item.expect.circuit_code != expect.circuit_code
    });
}

/// Route one datagram. Returns a source and sequence to ACK when the datagram
/// is kept for a serve that has not started. A matching waiter ACKs it itself.
///
/// An unbound serve is matched before any pending login from the same
/// endpoint, so a new `UseCircuitCode` is not swallowed by one nobody claimed.
/// While a login is waiting, later packets from that endpoint stay in its
/// burst. A `UseCircuitCode` with the same code, agent and session is
/// acknowledged and not queued again. Any other `UseCircuitCode` replaces the
/// entry and drops the old burst. An unreserved entry expires after 60
/// seconds. A code reserved at accept stays until that login is served or
/// its login-connect deadline passes. A serve that accepts a different code
/// drops the old burst as well.
fn route(shared: &SharedUdp, from: SocketAddr, bytes: Vec<u8>) -> Option<(SocketAddr, u32)> {
    let mut fan = shared
        .fan
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    if let Some(id) = fan.bound.get(&from).copied() {
        if let Some(inbox) = fan.senders.get(&id) {
            inbox.push(Datagram { from, bytes });
        }
        return None;
    }
    if bytes.len() > MAX_DATAGRAM {
        ferroan_diag::refuse(
            UDP_DATAGRAM,
            Kind::Hard,
            MAX_DATAGRAM as u64,
            bytes.len() as u64,
            "udp",
        );
        ferroan_diag::log_malformed("udp", &bytes, "datagram exceeds udp.datagram");
        return None;
    }
    let now = Instant::now();
    expire_pending(&mut fan, now);
    if let Some(packet) = use_circuit(&bytes)
        && let Some(pos) = fan
            .unbound
            .iter()
            .position(|waiter| expect_matches(&packet, &waiter.expect))
        && let Some(waiter) = fan.unbound.remove(pos)
    {
        // The new code won. Drop the burst HandleUseCircuitCode would remove
        // when the earlier login is no longer the one being accepted.
        fan.pending.retain(|login| login.from != from);
        fan.bound.insert(from, waiter.id);
        waiter.inbox.push(Datagram { from, bytes });
        return None;
    }
    if let Some(pos) = fan.pending.iter().position(|queued| queued.from == from) {
        if let Some(packet) = use_circuit(&bytes) {
            let same = fan
                .pending
                .get(pos)
                .and_then(|login| login.packets.front())
                .is_some_and(|stored| login_matches(&packet, stored));
            if same {
                // A live resend must not be the oldest login when the cache is full.
                if let Some(login) = fan.pending.remove(pos) {
                    fan.pending.push_back(login);
                }
                return Some((from, packet.sequence));
            }
            fan.pending.remove(pos);
            fan.pending.push_back(PendingLogin {
                from,
                seen: now,
                packets: VecDeque::from([bytes]),
            });
            return Some((from, packet.sequence));
        }
        let login = fan.pending.get_mut(pos)?;
        if login.packets.len() >= PENDING_BURST_CAP {
            ferroan_diag::refuse(
                UDP_PENDING_LOGIN_BURST,
                Kind::Hard,
                PENDING_BURST_CAP as u64,
                (login.packets.len() + 1) as u64,
                "udp",
            );
            return None;
        }
        login.packets.push_back(bytes);
        return None;
    }
    let packet = use_circuit(&bytes)?;
    if fan.pending.len() >= PENDING_LOGINS {
        ferroan_diag::drop_bound(
            UDP_PENDING_LOGINS,
            Kind::Hard,
            PENDING_LOGINS as u64,
            (fan.pending.len() + 1) as u64,
            "udp",
        );
        fan.pending.pop_front();
    }
    fan.pending.push_back(PendingLogin {
        from,
        seen: now,
        packets: VecDeque::from([bytes]),
    });
    Some((from, packet.sequence))
}

/// `LLUDPServer.cs` 1848–1851: the inbound packet thread stamps
/// `Scene.ThreadAlive(1)` as the first statement of every iteration and then
/// blocks in `packetInbox.TryTake(out incomingPacket, 4500)`, so with no viewer
/// connected the incoming stamp is rewritten about every 4500 ms and never
/// ages past the pin's 6000 ms window (`Scene.cs` 6078).
const INBOUND_STAMP_INTERVAL: Duration = Duration::from_millis(4500);
/// `LLUDPServer.cs` 1894 and 1944–1946: the outbound packet thread stamps
/// `Scene.ThreadAlive(2)` on every iteration and sleeps 100 ms while the scene
/// holds no client, so an idle region rewrites the outgoing stamp about ten
/// times a second.
const OUTBOUND_STAMP_INTERVAL: Duration = Duration::from_millis(100);

/// The region's packet liveness (Q690): the two `Scene.ThreadAlive` stamps on
/// the cadence the pin's two LLUDP packet threads write them on.
///
/// The pin's stamps are thread aliveness and not traffic, so a region with no
/// viewer keeps both packet bits and `Scene.GetHealth` answers 4 with flags 7
/// (`Scene.cs` 6078–6088). Ferroan has no such threads: its datagrams arrive on
/// the read loop above, which starts with the first session and stamps a
/// direction only when a datagram actually moves, and its sends are inline. An
/// idle region would therefore lose both bits and answer the pin's "still
/// starting" branch, which is the divergence this task closes.
///
/// It sends nothing, opens nothing and reads nothing. It writes the two stamps
/// and no packet: one task carries both cadences where the pin has two threads,
/// each direction on its own thread's idle interval. The socket's per-datagram
/// stamps still stand beside it and carry the busy case, where the pin's threads
/// iterate as fast as their packets let them.
///
/// The task runs while the circuit server does and is aborted with it, by
/// [`CircuitInner`'s `Drop`](CircuitInner), so a dropped server leaves no task
/// behind. It holds the health and nothing of the server's.
async fn packet_liveness(health: Arc<ferroan_scene::FrameHealth>) {
    let mut inbound = tokio::time::interval(INBOUND_STAMP_INTERVAL);
    let mut outbound = tokio::time::interval(OUTBOUND_STAMP_INTERVAL);
    // A runtime too busy to keep the cadence misses ticks. `Delay` waits out
    // the miss instead of firing the whole backlog at once, so the stamps stay
    // on the cadence and the age a query reads stays the pin's age.
    inbound.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    outbound.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    // There is no startup write, and none is needed: tokio's `interval` fires
    // its first tick at once, so the loop below stamps both directions on its
    // first poll. That is the pin's own order — `LLUDPServer.cs` 1848 stamps
    // before the wait at 1851 and 1894 before the one at 1946 — and the pin
    // makes no write outside its loop for Ferroan to mirror.
    loop {
        tokio::select! {
            _ = inbound.tick() => health.note_incoming(ferroan_scene::FrameHealth::now()),
            _ = outbound.tick() => health.note_outgoing(ferroan_scene::FrameHealth::now()),
        }
    }
}

async fn read_loop(shared: Arc<SharedUdp>) {
    let mut buf = [0u8; MAX_DATAGRAM + 1];
    loop {
        let received = shared.socket.recv_from(&mut buf).await;
        let (len, from) = match received {
            Ok(pair) => pair,
            Err(_) => {
                tokio::time::sleep(Duration::from_millis(1)).await;
                continue;
            }
        };
        let bytes = buf[..len].to_vec();
        if let Some((to, sequence)) = route(&shared, from, bytes) {
            State::immediate_ack(&shared.socket, to, sequence).await;
        }
    }
}

/// One accepted login's circuit code. Dropping it allows the 60 second expiry.
pub struct LoginReservation {
    shared: Arc<SharedUdp>,
    id: u64,
}

impl Drop for LoginReservation {
    fn drop(&mut self) {
        let mut fan = self
            .shared
            .fan
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        fan.reserved.retain(|item| item.id != self.id);
    }
}

/// One UDP listener with the region settings to announce.
///
/// Several logins share the socket. Each serve receives only its own peer,
/// plus the UseCircuitCode that opened it and the packets that arrived while
/// that login was still waiting. A login packet that arrives before its serve
/// is acknowledged and kept, with that burst, for that serve.
pub struct CircuitServer {
    inner: Arc<CircuitInner>,
}

impl Clone for CircuitServer {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl CircuitServer {
    pub async fn bind() -> Result<Self, CircuitError> {
        Self::bind_at(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).await
    }
    pub async fn bind_at(address: SocketAddr) -> Result<Self, CircuitError> {
        Ok(Self {
            inner: Arc::new(CircuitInner {
                shared: Arc::new(SharedUdp {
                    socket: CountingSocket::bind(address).await?,
                    fan: Mutex::new(Fan {
                        bound: HashMap::new(),
                        senders: HashMap::new(),
                        unbound: VecDeque::new(),
                        pending: VecDeque::new(),
                        reserved: Vec::new(),
                    }),
                }),
                handshake: Mutex::new(HandshakeConfig::for_region(Uuid::nil())),
                timing: Mutex::new(CircuitTiming::default()),
                reader: Mutex::new(None),
                liveness: Mutex::new(None),
                next_id: AtomicU64::new(1),
                scene_throttle: Mutex::new(SceneThrottle::configured(CircuitThrottle::default())),
                throttles: ThrottleBoard::new(),
                peers: ViewerPeerBoard::new(),
                chat: Mutex::new(None),
                waiting_chat: Mutex::new(HashMap::new()),
                login_scene: Mutex::new(None),
                outfit: Mutex::new(OutfitWindow::new()),
                names: Mutex::new(None),
                world_map: Mutex::new(None),
                groups_module: AtomicBool::new(false),
                presence_module: AtomicBool::new(true),
                caps: Mutex::new(None),
                teleport_hub: Mutex::new(None),
                home_source: Mutex::new(None),
                name_source: Mutex::new(None),
                landmark_source: Mutex::new(None),
                landmark_asset_source: Mutex::new(None),
                region_handle_source: Mutex::new(None),
            }),
        })
    }

    /// Arm the frame thread that owns login poses. Later serves post there.
    pub fn set_login_scene(&self, scene: LoginScene) {
        *self
            .inner
            .login_scene
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = Some(scene);
    }

    /// Hand this server the frame's live outfit map (Q917 FIX 1), the region's
    /// `TerrainFrame::outfit_window`. Later serves read it for the wearables
    /// reply; the region installs it beside [`Self::set_login_scene`], before
    /// the first serve.
    pub fn set_outfit_window(&self, outfit: OutfitWindow) {
        *self
            .inner
            .outfit
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = outfit;
    }

    /// Whether the region has a groups module registered.
    /// `HandleParcelDeedToGroup` (`LLClientView.cs` 12126-12133) returns
    /// before decoding while `m_GroupsModule is null` (12128-12129), so every
    /// later serve drops the 207 deed packet unless the region installed
    /// this. The region installs it from `GroupsClient::registered` at
    /// startup; a circuit the region has not armed drops it too, as the
    /// shipped unregistered module does.
    pub fn set_groups_module(&self, registered: bool) {
        self.inner
            .groups_module
            .store(registered, Ordering::Release);
    }

    /// Read the armed flag back. The region's startup test reads it from the
    /// very server `dispatch_circuits` armed from the parsed config; the read
    /// is the same `Acquire` the serve path takes and changes nothing.
    pub fn groups_module(&self) -> bool {
        self.inner.groups_module.load(Ordering::Acquire)
    }

    /// Whether the region loaded `PresenceModule`. `OnNewClient`
    /// (`PresenceModule.cs` 111-114) registers `requestonlinenotification`
    /// only from a loaded module, and `HandleGenericMessage`
    /// (`LLClientView.cs` 8983-8986) returns before it reads the packet when no
    /// handler was registered, so a region whose `[Modules]` section says
    /// `Setup_PresenceModule = disabled` (`RegionModulesControllerPlugin.cs`
    /// 259-266) asks the presence service nothing and sends nothing. The region
    /// installs it from the parsed config at startup; the shipped default is
    /// true, as the pin's stock region — which names no such key — loads the
    /// module.
    pub fn set_presence_module(&self, loaded: bool) {
        self.inner.presence_module.store(loaded, Ordering::Release);
    }

    /// Read the loaded flag back, on the serve path's own `Acquire`.
    pub fn presence_module(&self) -> bool {
        self.inner.presence_module.load(Ordering::Acquire)
    }

    /// Install the region's caps registry, which holds every served agent's
    /// event queue. `LLClientView.SendAgentGroupDataUpdate` (4221-4225) asks
    /// the scene for `IEventQueue` and hands the membership rows to
    /// `GroupMembershipData` as an `AgentGroupDataUpdate` event while that is
    /// not null, sending no packet; the 389 is its `else` (4228-4246). A
    /// circuit the region has not given a registry keeps that `else`, as a
    /// region with no event-queue module does.
    ///
    /// The registry is a set of handles, so a second install replaces the
    /// first rather than keeping it as [`Self::install_names`] does: nothing
    /// here owns a worker.
    pub fn set_caps_registry(&self, caps: CapsRegistry) {
        *self
            .inner
            .caps
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = Some(caps);
    }

    /// Record inbound and outbound datagrams. The region keeps running when this fails.
    pub fn open_datagram_log(&self, path: &std::path::Path) -> io::Result<()> {
        let log = DatagramLog::create(path)?;
        self.inner.shared.socket.set_log(Arc::new(log));
        Ok(())
    }

    /// Turn on local chat for every serve that later calls [`Self::attach_chat`].
    pub fn enable_chat(&self) {
        let mut chat = self
            .inner
            .chat
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if chat.is_none() {
            *chat = Some(RegionChat::new());
        }
    }

    /// Where a deliverer outside the serves reads this listener's chat seats
    /// at the moment it delivers: every live circuit seated for chat then,
    /// or nobody before [`Self::enable_chat`] or once the server is gone. The
    /// source holds the server weakly, so it never keeps the socket open.
    pub fn chat_audience_source(&self) -> crate::chat::AudienceSource {
        let inner = Arc::downgrade(&self.inner);
        Arc::new(move || {
            let chat = inner.upgrade().and_then(|inner| {
                inner
                    .chat
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .clone()
            });
            match chat {
                Some(chat) => chat.audience(),
                None => crate::chat::ChatAudience::empty(),
            }
        })
    }

    /// Record the login pose and name. A valid UseCircuitCode seats the viewer for chat.
    /// `owner` is the circuit generation. A view child already seated keeps its pose.
    pub fn attach_chat(&self, agent: Uuid, name: String, position: [f32; 3], owner: Uuid) {
        let chat = self
            .inner
            .chat
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        let Some(chat) = chat else {
            return;
        };
        let scene = self
            .inner
            .login_scene
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        if let Some(scene) = scene {
            let pose = LoginPose {
                position,
                rotation: LOGIN_ROTATION,
                velocity: [0.0, 0.0, 0.0],
                control_flags: 0,
                draw_distance: LOGIN_DRAW_DISTANCE,
            };
            let _ = scene(agent, SceneCall::Pose(pose, owner));
        }
        self.inner
            .waiting_chat
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(agent, (chat, name));
    }

    /// Keep `names` when this circuit has none yet, so creator inserts and
    /// `UUIDNameRequest` share one cache. A second install is left unused.
    pub fn install_names(&self, names: RegionNames) {
        let mut slot = self
            .inner
            .names
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if slot.is_none() {
            *slot = Some(names);
        }
    }

    /// Answer `UUIDNameRequest` on every later serve, from `source`. Call it
    /// on the tokio runtime: it starts the region's lookup queue. A cache
    /// already installed is left as it was.
    pub fn enable_names(&self, source: Arc<dyn crate::NameSource>) {
        self.install_names(RegionNames::start(source));
    }

    /// Keep `world` when this listener has none yet. A second install leaves
    /// the installed map as it was — [`Self::install_names`] leaves its cache
    /// the same way — and ends the discarded map's worker: `WorldMap::start`
    /// spawns on every call, and a worker whose map was never stored would
    /// otherwise run for the life of the process holding state nothing reads.
    /// A clone of the installed map shares its worker, which the discard
    /// leaves running.
    pub fn install_world_map(&self, world: WorldMap) {
        let mut slot = self
            .inner
            .world_map
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if slot.is_none() {
            *slot = Some(world);
        } else if let Some(stored) = slot.as_ref() {
            world.displaced(stored);
        }
    }

    /// Answer `MapBlockRequest` and `MapNameRequest` on every later serve, from
    /// `source` and `names`. Call it on the tokio runtime: it starts the
    /// region's map-block worker, which is the one thread `MapBlocksProcess`
    /// runs on, and the name worker `MapSearchModule`'s handler waits on here.
    /// A world map already installed is left as it was; the map this call
    /// starts is then discarded, and its workers end with the discard, so a
    /// repeated call leaves no worker running.
    pub fn enable_world_map(
        &self,
        source: Arc<dyn crate::world_map::MapBlockSource>,
        names: Arc<dyn crate::world_map::MapNameSource>,
        scope: Uuid,
        region_name: String,
    ) {
        self.install_world_map(WorldMap::start(source, names, scope, region_name));
    }

    /// Seat server-initiated teleports on every later serve (Q482c): `hub` is
    /// the region's seat map, whose deliver function the frame's teleport sink
    /// points at, `home` resolves `ServerTeleport::Home`'s `GridUserInfo`
    /// read (`EntityTransferModule.TeleportHome` 1722, 1742), `name` resolves
    /// `ServerTeleport::RegionName`'s `GetRegionByName` read (`Scene.cs` 5407,
    /// Q511) and `landmark` resolves `ServerTeleport::Landmark`'s
    /// `GetRegionByUUID` read (`EntityTransferModule.RequestTeleportLandmark`
    /// 1652, Q482e), `landmark_asset` resolves a
    /// `TeleportLandmarkRequest`'s `m_assetService.Get` read
    /// (`LLClientView.cs` 10717, Q916) and `region_handle` resolves a
    /// `RegionHandleRequest`'s `GetRegionByUUID` read
    /// (`ServiceThrottleModule.cs` 125, Q916). The region installs all six
    /// before logins are enabled, the way it installs the parcel sink; a hub
    /// installed later seats only the serves that start after it. An installed
    /// hub or source is left as it was.
    ///
    /// The last two are not `ServerTeleport` specs and never reach the frame:
    /// their packets arrive on the viewer's own circuit and the pin runs both
    /// reads from `LLClientView`'s handler, so the reads join the same install
    /// and the same seat as the four they resemble.
    #[allow(clippy::too_many_arguments)]
    pub fn install_server_teleport(
        &self,
        hub: ServerTeleportHub,
        home: Arc<dyn HomeSource>,
        name: Arc<dyn TeleportNameSource>,
        landmark: Arc<dyn LandmarkRegionSource>,
        landmark_asset: Arc<dyn LandmarkAssetSource>,
        region_handle: Arc<dyn RegionHandleSource>,
    ) {
        let mut slot = self
            .inner
            .teleport_hub
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if slot.is_none() {
            *slot = Some(hub);
        }
        let mut home_slot = self
            .inner
            .home_source
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if home_slot.is_none() {
            *home_slot = Some(home);
        }
        let mut name_slot = self
            .inner
            .name_source
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if name_slot.is_none() {
            *name_slot = Some(name);
        }
        let mut landmark_slot = self
            .inner
            .landmark_source
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if landmark_slot.is_none() {
            *landmark_slot = Some(landmark);
        }
        let mut landmark_asset_slot = self
            .inner
            .landmark_asset_source
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if landmark_asset_slot.is_none() {
            *landmark_asset_slot = Some(landmark_asset);
        }
        let mut region_handle_slot = self
            .inner
            .region_handle_source
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if region_handle_slot.is_none() {
            *region_handle_slot = Some(region_handle);
        }
    }

    /// `Scene.CacheUserName` for a resident of this grid: the arrival's names.
    pub fn cache_arrival_name(&self, agent: Uuid, first: &str, last: &str) {
        let names = self
            .inner
            .names
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        if let Some(names) = names {
            names.add_arrival(agent, first, last);
        }
    }

    fn take_waiting_chat(&self, agent: Uuid) -> Option<(RegionChat, String)> {
        self.inner
            .waiting_chat
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .remove(&agent)
    }
    pub fn with_udp_counters(self, udp: Arc<UdpCounters>) -> Self {
        self.inner.shared.socket.set_counters(udp);
        self
    }
    /// Attach the region's frame health (Q805), the same `Arc` the frame's
    /// handle holds. The socket stamps `Scene.ThreadAlive`'s two directions
    /// (`Scene.cs` 6468–6479) on every datagram it receives and sends, and this
    /// is where the region's packet liveness task starts too
    /// ([`packet_liveness`]): the pin's stamps come from its LLUDP packet
    /// threads rather than from the socket, and those threads run from the
    /// region's start, so an idle region keeps both bits from here on.
    /// [docs/found/Q805.md](../../../docs/found/Q805.md) records what the
    /// socket's own stamps leave, and Q690 the cadence beside them.
    #[must_use]
    pub fn with_frame_health(self, health: Arc<ferroan_scene::FrameHealth>) -> Self {
        self.inner.shared.socket.set_health(Arc::clone(&health));
        self.start_packet_liveness(health);
        self
    }

    /// Start this server's packet liveness task, unless one is already running.
    /// A second attach leaves the first task running, as [`Self::ensure_reader`]
    /// leaves its reader.
    fn start_packet_liveness(&self, health: Arc<ferroan_scene::FrameHealth>) {
        let mut slot = self
            .inner
            .liveness
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if slot.is_some() {
            return;
        }
        *slot = Some(tokio::spawn(packet_liveness(health)));
    }
    pub fn with_handshake(self, handshake: HandshakeConfig) -> Self {
        *self
            .inner
            .handshake
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = handshake;
        self
    }
    pub fn with_timing(self, timing: CircuitTiming) -> Result<Self, CircuitError> {
        if !timing.valid() {
            return Err(CircuitError::InvalidTiming);
        }
        *self
            .inner
            .timing
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = timing;
        Ok(self)
    }
    /// Set the listener's client and scene caps. Circuits opened before this
    /// call keep the previous scene bucket, so call it before serving.
    pub fn with_throttle(self, caps: CircuitThrottle) -> Self {
        *self
            .inner
            .scene_throttle
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = SceneThrottle::configured(caps);
        self
    }
    /// `GetThrottlesPacked(1)` for the agent whose circuit is serving.
    pub fn pack_agent_throttles(&self, agent: Uuid) -> Option<[u8; 28]> {
        self.inner.throttles.share(agent)?.pack_array()
    }

    /// `SetThrottles` on that circuit. False when no tree is published.
    /// A short or non-numeric blob leaves the rates unchanged.
    pub fn set_agent_throttles(&self, agent: Uuid, data: &[u8], factor: f32) -> bool {
        let Some(share) = self.inner.throttles.share(agent) else {
            return false;
        };
        share.set_throttles(data, factor);
        true
    }

    /// The seven requested drips, Resend through Asset.
    pub fn agent_throttle_drips(&self, agent: Uuid) -> Option<[f32; 7]> {
        self.inner.throttles.share(agent)?.requested_drips()
    }

    /// Publish a stock tree for `agent` until the lease drops.
    /// A circuit serve of the same agent replaces it.
    pub fn open_agent_throttle(&self, agent: Uuid) -> ThrottleLease {
        let scene = Arc::clone(
            &self
                .inner
                .scene_throttle
                .lock()
                .unwrap_or_else(|poison| poison.into_inner()),
        );
        let share = ThrottleShare::open(Arc::clone(&scene), scene.client_max(), 1.0);
        self.inner.throttles.publish(agent, share)
    }

    pub fn local_addr(&self) -> Result<SocketAddr, CircuitError> {
        Ok(self.inner.shared.socket.local_addr()?)
    }

    /// A handle on this server's viewer-address board (Q374a), for the region's
    /// login-scene closure to read at the arrival seat: the address published
    /// for an agent is the peer its `UseCircuitCode` opened, cleared when that
    /// serve ends. The pin's `IsFromOwnersViewerInRegion` compares it to the
    /// request's trimmed `x-remote-ip` (`LSLSystemAPI.cs` 15387, 15389–15390),
    /// reading the IP half with no port and no forwarded-for header.
    ///
    /// The handle is deliberately not the server. The closure the region hands
    /// to [`Self::set_login_scene`] is stored on `CircuitInner`, so one that
    /// captured this server would hold an `Arc<CircuitInner>` from inside the
    /// very field that owns it: the reference count would never reach zero,
    /// `Drop for CircuitInner` would never run, and a region stop would leave
    /// the reader task spawned and the UDP socket bound. [`ViewerAddresses`]
    /// holds the board and nothing that points back.
    pub fn viewer_addresses(&self) -> ViewerAddresses {
        ViewerAddresses(Arc::clone(&self.inner.peers))
    }

    /// Reserve `expect` when the login is accepted, before the group and
    /// avatar lookups. A pending `UseCircuitCode` for that code is kept past
    /// the 60 second cache until this login is served or `until`. `None`
    /// means the login has no connect deadline. Drop the reservation when
    /// the accepted login is discarded.
    pub fn reserve_login(&self, expect: CircuitExpect, until: Option<Instant>) -> LoginReservation {
        let id = self.inner.next_id.fetch_add(1, Ordering::Relaxed);
        let mut fan = self
            .inner
            .shared
            .fan
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        fan.reserved.push(ReservedLogin { id, expect, until });
        LoginReservation {
            shared: Arc::clone(&self.inner.shared),
            id,
        }
    }

    /// Logins reserved at accept and not yet released by the serve.
    pub fn reserved_logins(&self) -> usize {
        self.inner
            .shared
            .fan
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .reserved
            .len()
    }

    fn ensure_reader(&self) {
        let mut reader = self
            .inner
            .reader
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if reader.is_some() {
            return;
        }
        let shared = Arc::clone(&self.inner.shared);
        *reader = Some(tokio::spawn(async move { read_loop(shared).await }));
    }

    fn open_session(&self, expect: CircuitExpect) -> SessionSock {
        self.ensure_reader();
        let id = self.inner.next_id.fetch_add(1, Ordering::Relaxed);
        let inbox = Arc::new(Inbox::new());
        let mut fan = self
            .inner
            .shared
            .fan
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        fan.senders.insert(id, Arc::clone(&inbox));
        expire_pending(&mut fan, Instant::now());
        if let Some(pos) = fan.pending.iter().position(|queued| {
            queued
                .packets
                .front()
                .is_some_and(|bytes| datagram_matches(bytes, &expect))
        }) && let Some(login) = fan.pending.remove(pos)
        {
            fan.bound.insert(login.from, id);
            let source = login.from;
            for bytes in login.packets {
                inbox.push(Datagram {
                    from: source,
                    bytes,
                });
            }
        } else {
            fan.unbound.push_back(UnboundServe {
                id,
                expect,
                inbox: Arc::clone(&inbox),
            });
        }
        // The login is being served, so a later pending entry for this code
        // keeps the ordinary 60 second expiry.
        release_reservation(&mut fan, &expect);
        SessionSock {
            shared: Arc::clone(&self.inner.shared),
            id,
            inbox,
        }
    }
    /// Serve one authorized viewer until LogoutReply. Datagram errors are
    /// tolerated until inactivity. The outer deadline is only a test guard.
    #[cfg(test)]
    pub async fn serve_one(
        &self,
        expect: CircuitExpect,
        timeout: Duration,
    ) -> Result<(), CircuitError> {
        tokio::time::timeout(
            timeout,
            self.serve_one_with_arrival(expect, ArrivalConfig::default()),
        )
        .await
        .map_err(|_| CircuitError::Timeout)?
    }

    /// Serve an accepted login with its actual start position and the region's
    /// current handle and channel/version. Sends arrival once after the viewer
    /// completes movement; later scene traffic remains with its task.
    pub async fn serve_one_with_arrival(
        &self,
        expect: CircuitExpect,
        arrival: ArrivalConfig,
    ) -> Result<(), CircuitError> {
        self.serve_with_reporting(expect, arrival, None, None, None)
            .await
    }

    /// Serve one accepted generation and notify its dispatcher exactly once
    /// when validated movement makes it root. The dispatcher must complete or
    /// drop the token after bounded service work before arrival can be sent.
    /// Keep the receiver local to this generation; do not forward it to a
    /// detached task that could outlive circuit replacement or logout.
    pub async fn serve_one_with_arrival_reporting(
        &self,
        expect: CircuitExpect,
        arrival: ArrivalConfig,
        root_arrival: oneshot::Sender<RootArrival>,
    ) -> Result<(), CircuitError> {
        self.serve_with_reporting(expect, arrival, Some(root_arrival), None, None)
            .await
    }

    /// A ViaLogin circuit waits for the region's login-connect deadline until
    /// its first valid UseCircuitCode; thereafter ordinary inactivity applies.
    pub async fn serve_login(
        &self,
        expect: CircuitExpect,
        arrival: ArrivalConfig,
        root_arrival: oneshot::Sender<RootArrival>,
        connected: oneshot::Sender<()>,
        stop: oneshot::Receiver<CircuitStop>,
    ) -> Result<(), CircuitError> {
        self.serve_with_reporting(
            expect,
            arrival,
            Some(root_arrival),
            Some(connected),
            Some(stop),
        )
        .await
    }

    async fn serve_with_reporting(
        &self,
        expect: CircuitExpect,
        arrival: ArrivalConfig,
        root_arrival: Option<oneshot::Sender<RootArrival>>,
        connected: Option<oneshot::Sender<()>>,
        stop: Option<oneshot::Receiver<CircuitStop>>,
    ) -> Result<(), CircuitError> {
        let chat = self.take_waiting_chat(expect.agent_id);
        if !arrival.valid() {
            return Err(CircuitError::InvalidArrival);
        }
        let session = self.open_session(expect);
        let mut handshake = self
            .inner
            .handshake
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        if handshake.region_id.is_nil() {
            handshake.region_id = expect.region_id;
        }
        let timing = *self
            .inner
            .timing
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let login_scene = self
            .inner
            .login_scene
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        let outfit = self
            .inner
            .outfit
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        let scene = Arc::clone(
            &self
                .inner
                .scene_throttle
                .lock()
                .unwrap_or_else(|poison| poison.into_inner()),
        );
        let names = self
            .inner
            .names
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .as_ref()
            .map(RegionNames::circuit);
        let world_map = self
            .inner
            .world_map
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        let groups_module = self.inner.groups_module.load(Ordering::Acquire);
        let presence_module = self.inner.presence_module.load(Ordering::Acquire);
        let caps = self
            .inner
            .caps
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        let teleport_hub = self
            .inner
            .teleport_hub
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        let home = self
            .inner
            .home_source
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        let name = self
            .inner
            .name_source
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        let landmark = self
            .inner
            .landmark_source
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        let landmark_asset = self
            .inner
            .landmark_asset_source
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        let region_handle = self
            .inner
            .region_handle_source
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        serve_socket_reporting(
            &session,
            expect,
            handshake,
            arrival,
            timing,
            self.inner.shared.socket.counters(),
            scene,
            ServeExtra {
                root_arrival,
                connected,
                // A login that arrived early is already queued on `session`.
                pending: None,
                stop,
                chat,
                login_scene,
                outfit,
                names,
                world_map,
                groups_module,
                presence_module,
                caps,
                teleport_hub,
                home,
                name,
                landmark,
                landmark_asset,
                region_handle,
                throttles: Some(Arc::clone(&self.inner.throttles)),
                peers: Some(Arc::clone(&self.inner.peers)),
                #[cfg(test)]
                seated: None,
            },
        )
        .await
    }
}

/// Signals that belong to one serve and are absent in the plain test helper.
struct ServeExtra<'a> {
    root_arrival: Option<oneshot::Sender<RootArrival>>,
    connected: Option<oneshot::Sender<()>>,
    pending: Option<&'a PendingUseCircuit>,
    stop: Option<oneshot::Receiver<CircuitStop>>,
    chat: Option<(RegionChat, String)>,
    login_scene: Option<LoginScene>,
    /// The frame's live outfit map (Q917 FIX 1). The default is an empty window,
    /// which answers `None` for every agent and leaves the reply on the seated
    /// snapshot.
    outfit: OutfitWindow,
    names: Option<(CircuitNames, mpsc::Receiver<(Uuid, UserName)>)>,
    world_map: Option<WorldMap>,
    /// Whether the region has a groups module registered: the 207 deed
    /// packet is dropped without one.
    groups_module: bool,
    /// Whether the region loaded `PresenceModule`, which registers
    /// `requestonlinenotification`. True unless the region's config says
    /// `disabled`.
    presence_module: bool,
    /// The region's caps registry, holding the served agents' event queues
    /// (Q758). Absent in tests and on a circuit the region has not armed.
    caps: Option<CapsRegistry>,
    /// The region's server-teleport hub and home read (Q482c). The serve seats
    /// the agent on the hub when the viewer opens, the way it takes the chat
    /// seat. Absent in tests and on a circuit the region has not armed.
    teleport_hub: Option<ServerTeleportHub>,
    home: Option<Arc<dyn HomeSource>>,
    /// The region's region-by-name read for `ServerTeleport::RegionName`
    /// (Q511). Absent with `home`.
    name: Option<Arc<dyn TeleportNameSource>>,
    /// The region's region-by-uuid read for `ServerTeleport::Landmark`
    /// (Q482e). Absent with `home`.
    landmark: Option<Arc<dyn LandmarkRegionSource>>,
    /// The region's landmark-asset read for a `TeleportLandmarkRequest`
    /// (Q916). Absent with `home`.
    landmark_asset: Option<Arc<dyn LandmarkAssetSource>>,
    /// The region's region-handle read for a `RegionHandleRequest` (Q916).
    /// Absent with `home`.
    region_handle: Option<Arc<dyn RegionHandleSource>>,
    throttles: Option<Arc<ThrottleBoard>>,
    /// The region's viewer-address board, published on `UseCircuitCode` so the
    /// scene can read the owner viewer's circuit address back (Q374a). Absent in
    /// unit tests that do not drive a login scene.
    peers: Option<Arc<ViewerPeerBoard>>,
    /// A viewer already seated, so the first reliable send can be its chat.
    #[cfg(test)]
    seated: Option<SeatedViewer>,
}

#[cfg(test)]
struct SeatedViewer {
    peer: SocketAddr,
    seat: ChatSeat,
}

#[cfg(test)]
async fn serve_socket(
    sock: &impl DatagramIo,
    expect: CircuitExpect,
    handshake: HandshakeConfig,
    arrival: ArrivalConfig,
    timing: CircuitTiming,
) -> Result<(), CircuitError> {
    serve_socket_reporting(
        sock,
        expect,
        handshake,
        arrival,
        timing,
        None,
        SceneThrottle::stock(),
        ServeExtra {
            root_arrival: None,
            connected: None,
            pending: None,
            stop: None,
            chat: None,
            login_scene: None,
            outfit: OutfitWindow::default(),
            names: None,
            world_map: None,
            groups_module: false,
            presence_module: true,
            caps: None,
            teleport_hub: None,
            home: None,
            name: None,
            landmark: None,
            landmark_asset: None,
            region_handle: None,
            throttles: None,
            peers: None,
            #[cfg(test)]
            seated: None,
        },
    )
    .await
}

fn take_stop(stop: &mut Option<oneshot::Receiver<CircuitStop>>) -> Option<CircuitStop> {
    let rx = stop.as_mut()?;
    match rx.try_recv() {
        Ok(kind) => {
            *stop = None;
            Some(kind)
        }
        Err(oneshot::error::TryRecvError::Empty) => None,
        Err(oneshot::error::TryRecvError::Closed) => {
            *stop = None;
            None
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn serve_socket_reporting(
    sock: &impl DatagramIo,
    expect: CircuitExpect,
    handshake: HandshakeConfig,
    arrival: ArrivalConfig,
    timing: CircuitTiming,
    udp: Option<Arc<UdpCounters>>,
    scene: Arc<SceneThrottle>,
    mut extra: ServeExtra<'_>,
) -> Result<(), CircuitError> {
    let mut state = State::with_scene(handshake, arrival, timing, scene)?;
    let _throttle_lease = extra.throttles.as_ref().map(|board| {
        board.publish_applying(
            expect.agent_id,
            state.throttle.clone(),
            state.return_slot.as_ref(),
        )
    });
    state.udp = udp;
    state.root_arrival = extra.root_arrival;
    state.connection_opened = extra.connected;
    state.login_scene = extra.login_scene;
    state.outfit = extra.outfit;
    state.peers = extra.peers;
    state.groups_module = extra.groups_module;
    state.presence_module = extra.presence_module;
    state.caps = extra.caps;
    // The 386 bridges answer off this loop, as C#'s async packet registration
    // does; the channel carries finished answers back to the select loop.
    let mut group_rx = None;
    if state.login_scene.is_some() {
        let (tx, rx) = mpsc::channel(MAX_GROUP_UPDATES);
        state.group = Some(GroupUpdates {
            tx,
            inflight: Arc::new(AtomicUsize::new(0)),
        });
        group_rx = Some(rx);
    }
    // Q758's four group requests bridge the same way, on their own channel and
    // their own in-flight count: the 386's bound and its `client.group-updates`
    // readout are Q745's and stay as they are, so these count against
    // `client.group-requests` instead. Q759's first FIX gave them their own
    // worker as well, which this used to lack — see `spawn_group_requests` and
    // there for why the pin's three handlers do not share the engine below.
    let mut group_request_rx = None;
    if let Some(scene) = state.login_scene.clone() {
        let (engine, rx) = spawn_group_requests(scene);
        state.group_requests = Some(engine);
        group_request_rx = Some(rx);
    }
    // Q885's (169) bridges the same way and on its own channel and its own
    // in-flight count. It answers from the region frame rather than from a
    // service, so it does not join the `m_asyncPacketProcess` queue below: that
    // queue exists to keep one dictionary's calls in order, and a frame post
    // holds no call whose ordering with them matters.
    let mut avatar_properties_rx = None;
    if state.login_scene.is_some() {
        let (tx, rx) = mpsc::channel(MAX_AVATAR_PROPERTIES);
        state.avatar_properties = Some(AvatarPropertiesBridges {
            tx,
            inflight: Arc::new(AtomicUsize::new(0)),
        });
        avatar_properties_rx = Some(rx);
    }
    // Q862's `GenericMessage` methods and Q860's four profile reads bridge
    // together, on one queue and one worker: 261 is registered async at
    // `LLClientView.cs` 8536 and `ProcessPacketMethod` (786) puts the whole
    // handler on the client's `m_asyncPacketProcess` engine (555), whose
    // concurrency is 1 (`JobEngine.cs` 71, 75 and 246). That one engine carries
    // both halves of the one dictionary the two modules fill, so one task per
    // circuit drains one queue for them and a later presence request cannot
    // overtake an earlier profile read; each row keeps its own count and its own
    // bound, `client.generic-requests` and `client.profile-requests`.
    let mut async_rx = None;
    if let Some(scene) = state.login_scene.clone() {
        let (engine, rx) = spawn_async_engine(scene, expect.agent_id);
        state.async_engine = Some(engine);
        async_rx = Some(rx);
    }
    let mut name_rx = match extra.names {
        Some((names, rx)) => {
            state.names = Some(names);
            Some(rx)
        }
        None => None,
    };
    state.map_blocks = extra
        .world_map
        .map(|world| CircuitWorldMap::new(world, expect.agent_id));
    let mut hop_rx = state.hop_rx.take();
    let entity_wake = state.feed.as_ref().map(|feed| Arc::clone(&feed.wake));
    state.pending_chat = extra.chat;
    state.pending_hub = extra.teleport_hub;
    state.home_source = extra.home;
    state.name_source = extra.name;
    state.landmark_source = extra.landmark;
    state.landmark_asset_source = extra.landmark_asset;
    state.region_handle_source = extra.region_handle;
    #[cfg(test)]
    if let Some(seated) = extra.seated {
        state.peer = Some(seated.peer);
        state.chat = Some(seated.seat);
    }
    // One byte past the cap so Linux `recvfrom` can report an oversize datagram
    // instead of silently truncating it to `MAX_DATAGRAM`.
    let mut buf = [0u8; MAX_DATAGRAM + 1];
    loop {
        match state.maintain(sock).await {
            Ok(()) => {}
            Err(CircuitError::Departed) => return Ok(()),
            Err(error) => return Err(error),
        }
        if let Some(kind) = take_stop(&mut extra.stop) {
            return state.finish_close(sock, &expect, kind).await;
        }
        // Only a serve that has not mapped a peer may consume a UseCircuitCode
        // saved while the previous circuit was still running.
        if state.peer.is_none() {
            let queued = extra.pending.and_then(|slot| {
                // INFALLIBLE: the pending slot is locked only to push or take one datagram.
                #[allow(clippy::unwrap_used)]
                slot.lock().unwrap().take()
            });
            if let Some((from, bytes)) = queued {
                if let Ok(packet) = packet::parse_packet(&bytes)
                    && state
                        .handle(sock, from, &expect, &packet, bytes.len())
                        .await?
                {
                    return Ok(());
                }
                continue;
            }
        }
        let wait = state.time_until_work();
        if wait.is_zero() {
            continue;
        }
        let return_wait = state.return_wait;
        let return_slot = state.return_slot.clone();
        // Reporting belongs to the scene transition, not the UDP transport.
        // Keep ACKs, pings, retries and inactivity alive while services finish.
        // A dropped stop sender is not a shutdown: the branch then stays pending.
        let received = tokio::select! {
            biased;
            stopped = std::future::poll_fn(|cx| match extra.stop.as_mut() {
                Some(rx) => std::pin::Pin::new(rx).poll(cx),
                None => std::task::Poll::Pending,
            }), if extra.stop.is_some() => {
                extra.stop = None;
                if let Ok(kind) = stopped {
                    return state.finish_close(sock, &expect, kind).await;
                }
                continue;
            }
            command = async {
                match hop_rx.as_mut() {
                    Some(rx) => rx.recv().await,
                    None => std::future::pending().await,
                }
            }, if hop_rx.is_some() => {
                match command {
                    Some(command) => {
                        state.apply_hop(sock, command).await?;
                        if state.leave {
                            return Ok(());
                        }
                    }
                    None => hop_rx = None,
                }
                continue;
            }
            bound = async {
                match state.chat.as_mut() {
                    Some(seat) => seat.rx.recv().await,
                    None => std::future::pending().await,
                }
            }, if state.chat.is_some() => {
                if let Some(bound) = bound
                    && let Some(peer) = state.peer
                {
                    match bound {
                        ViewerBound::Chat(message) => {
                            state.send_message(sock, peer, &message, true).await?;
                        }
                        ViewerBound::Alert(message) => {
                            // `SendAgentAlertMessage` queues on the task category.
                            state.enqueue_task(&message)?;
                        }
                    }
                } else {
                    state.chat = None;
                }
                continue;
            }
            server_command = async {
                match state.teleport_seat.as_mut() {
                    Some(seat) => seat.rx.recv().await,
                    None => std::future::pending().await,
                }
            }, if state.teleport_seat.is_some() => {
                if let Some(command) = server_command
                    && let Some(peer) = state.peer
                {
                    state
                        .server_teleport_command(sock, peer, &expect, command)
                        .await?;
                } else {
                    state.teleport_seat = None;
                }
                continue;
            }
            answer = async {
                match name_rx.as_mut() {
                    Some(rx) => rx.recv().await,
                    None => std::future::pending().await,
                }
            }, if name_rx.is_some() && state.peer.is_some() => {
                match answer {
                    Some((id, name)) => state.enqueue_name(id, &name)?,
                    None => name_rx = None,
                }
                continue;
            }
            group_answer = async {
                match group_rx.as_mut() {
                    Some(rx) => rx.recv().await,
                    None => std::future::pending().await,
                }
            }, if group_rx.is_some() => {
                match group_answer {
                    Some(data) => {
                        state.send_agent_data_update(&expect, data)?;
                    }
                    None => group_rx = None,
                }
                continue;
            }
            group_request_answer = async {
                match group_request_rx.as_mut() {
                    Some(rx) => rx.recv().await,
                    None => std::future::pending().await,
                }
            }, if group_request_rx.is_some() => {
                match group_request_answer {
                    Some(GroupRequest::Activate(update)) => {
                        state.send_group_data_update(&expect, update)?;
                    }
                    Some(GroupRequest::Create(reply)) => {
                        // `GroupsModule.CreateGroup` (1013-1016) sends the reply
                        // and then the group data, and sends the data only inside
                        // the `!groupID.IsZero()` branch. Q759's second FIX split
                        // that data off: the founder's (387) and the title leave
                        // as [`GroupRequest::CreateAgentData`], the rows as
                        // [`GroupRequest::CreateMemberships`], and each arrives
                        // here as its own part of this request, so this arm queues
                        // the (340) and nothing else, on a refusal and on a
                        // success alike.
                        state.send_create_group_reply(&expect, reply)?;
                    }
                    Some(GroupRequest::CreateAgentData(agent_data, title)) => {
                        // The second of the create's three points (Q759 FIX 2):
                        // `SendDataUpdate`'s own two sends at `GroupsModule.cs`
                        // 1640-1649, the 387 and the title post between it and
                        // the rows, which is the order
                        // [`Self::send_group_data_update`] runs the three in for a
                        // (368) and leaves the rows to the third part.
                        state.send_group_agent_data(&expect, agent_data, title)?;
                    }
                    Some(GroupRequest::CreateMemberships(memberships)) => {
                        // The third of the create's three points (Q759 FIX 2):
                        // `SendAgentGroupDataUpdate` reads the rows at
                        // `GroupsModule.cs` 1552 and sends them at 1554-1555. A
                        // read that fails sends nothing here and does not take the
                        // two parts already out with it.
                        state.send_group_memberships(&expect, memberships)?;
                    }
                    Some(GroupRequest::Update(alert)) => {
                        // `GroupsModule.UpdateGroupInfo` (955-958) alerts only on
                        // a false return, with `modal` false at 957, and both
                        // connectors leave the out `reason` empty, so the text is
                        // empty and `SendAgentAlertMessage`'s slash rule
                        // (3232-3243) turns it into "/". A successful update
                        // queues nothing.
                        state.send_agent_alert(&expect, &alert, false)?;
                    }
                    Some(GroupRequest::Names(names)) => state.send_group_names(names)?,
                    Some(GroupRequest::Members {
                        group,
                        request_id,
                        members,
                    }) => {
                        state.send_group_members(&expect, group, request_id, members)?;
                    }
                    Some(GroupRequest::Titles {
                        group,
                        request_id,
                        titles,
                    }) => {
                        state.send_group_titles(&expect, group, request_id, titles)?;
                    }
                    Some(GroupRequest::Profile { group, profile }) => {
                        // The pin rewinds the quiet window only after a reply
                        // actually went out (`LLClientView.cs` 11935-11938), and
                        // only while the reply's group is still the one the stamp
                        // holds. A group with no row answers
                        // [`SceneReply::Missing`], which posts nothing and never
                        // reaches this arm, so it keeps the full ten seconds from
                        // its request.
                        if state.send_group_profile(&expect, profile)? {
                            state.rewind_group_profile_quiet(group);
                        }
                    }
                    Some(GroupRequest::Notices { group, notices }) => {
                        // `HandleGroupNoticesListRequest` (12135-12167): one (59)
                        // per request however many rows the module returned, out on
                        // `ThrottleOutPacketType.Task` (12166). The group rides
                        // because the reply echoes it and the serve loop holds no
                        // per-request state beside this channel.
                        state.send_group_notices(&expect, group, notices)?;
                    }
                    None => group_request_rx = None,
                }
                continue;
            }
            avatar_properties_answer = async {
                match avatar_properties_rx.as_mut() {
                    Some(rx) => rx.recv().await,
                    None => std::future::pending().await,
                }
            }, if avatar_properties_rx.is_some() => {
                match avatar_properties_answer {
                    Some(AvatarPropertiesAnswer::Profile(profile)) => {
                        // `UserProfileModule.cs` 1650-1654 sends the (171) and
                        // then the (172) for the NPC arm, and 186-190 sends those
                        // two and then the (173) event for the resident route, in
                        // that order; both go to `remoteClient` — the circuit this
                        // channel belongs to, which is the only place that knows the
                        // viewer that asked. The (169) that arrived on another
                        // circuit is never answered from here. One door for the
                        // pair, because the outbound room for both has to be
                        // measured before the first append: `send_avatar_profile`
                        // reserves it and drops the pair under
                        // `client.avatar-properties-outbound` when the reliable
                        // window cannot carry it.
                        state.send_avatar_profile(&expect, &profile)?;
                    }
                    None => avatar_properties_rx = None,
                }
                continue;
            }
            async_answer = async {
                match async_rx.as_mut() {
                    Some(rx) => rx.recv().await,
                    None => std::future::pending().await,
                }
            }, if async_rx.is_some() => {
                // One arm for all three rows, as the pin's one engine gives one:
                // the answers come back in the order the jobs ran and every send
                // here goes onto the one outbox, so a (42) the classifieds handler
                // wrote (`LLClientView.cs` 4411-4435) leaves before a (322) a
                // later presence job wrote (3446-3462), and not after it as two
                // ready arms of a `select!` would.
                match async_answer {
                    Some(AsyncAnswer::Presence(GenericAnswer::PresenceNotifications(
                        notices,
                    ))) => {
                        state.apply_generic_answer(notices)?;
                    }
                    Some(AsyncAnswer::Profile(ProfileRequest::Classifieds {
                        target,
                        classifieds,
                    })) => {
                        state.send_classifieds_reply(&expect, target, classifieds)?;
                    }
                    Some(AsyncAnswer::Profile(ProfileRequest::Notes { target, notes })) => {
                        state.send_notes_reply(&expect, target, notes)?;
                    }
                    Some(AsyncAnswer::Profile(ProfileRequest::Picks { target, picks })) => {
                        state.send_picks_reply(&expect, target, picks)?;
                    }
                    Some(AsyncAnswer::Profile(ProfileRequest::PickInfo(info))) => {
                        state.send_pick_info_reply(&expect, info)?;
                    }
                    Some(AsyncAnswer::Profile(ProfileRequest::ClassifiedInfo(info))) => {
                        state.send_classified_info_reply(&expect, *info)?;
                    }
                    Some(AsyncAnswer::Profile(ProfileRequest::UserInfo {
                        im_via_email,
                        visible,
                        email,
                    })) => {
                        state.send_user_info_reply(&expect, im_via_email, visible, &email)?;
                    }
                    // Q921: the (174)'s job finished with the (169) the pin re-enters
                    // at 1785, so the refreshed page goes out through the one door
                    // the (169) itself uses — the pair's reservation and the task
                    // queue both inside — and the (173) it raises for the asker goes
                    // onto this circuit's caps queue from the same call.
                    Some(AsyncAnswer::Profile(ProfileRequest::AvatarProfile(profile))) => {
                        state.send_avatar_profile(&expect, &profile)?;
                    }
                    Some(AsyncAnswer::Profile(ProfileRequest::Alert { message, modal })) => {
                        state.send_agent_alert(&expect, &message, modal)?;
                    }
                    // Q920: the (26) search answered. The (28) goes out on the
                    // same Task category and in the same order as the (42) and
                    // the (322) above, because the pin's one engine wrote them
                    // all onto the one outbox (`LLClientView.cs` 3110, 3141 and
                    // 3158 against 4434 and 3461).
                    Some(AsyncAnswer::Picker(answer)) => {
                        state.send_avatar_picker_reply(&expect, answer.query_id, answer.users)?;
                    }
                    None => async_rx = None,
                }
                continue;
            }
            _ = async {
                match &mut state.arrival_completion {
                    Some(completion) => { let _ = completion.await; }
                    None => std::future::pending::<()>().await,
                }
            } => {
                state.arrival_completion = None;
                if let Some(peer) = state.peer {
                    state.send_arrival(sock, peer, &expect).await?;
                }
                continue;
            }
            pose = async {
                if return_wait {
                    match &return_slot {
                        Some(slot) => slot.wait_update(crate::return_hop::UPDATE_WAIT).await,
                        None => std::future::pending().await,
                    }
                } else {
                    std::future::pending().await
                }
            } => {
                state.return_wait = false;
                if let Some(pose) = pose {
                    state.finish_return(expect.agent_id, pose).await?;
                } else {
                    // The update did not arrive. A later movement can try again.
                    state.return_started = false;
                }
                continue;
            }
            _ = async {
                match &entity_wake {
                    Some(wake) => wake.notified().await,
                    None => std::future::pending().await,
                }
            }, if entity_wake.is_some() && state.peer.is_some() => {
                // An offer is waiting. `maintain` takes it on the next pass.
                continue;
            }
            received = tokio::time::timeout(wait, sock.recv_from(&mut buf)) => received,
        };
        let (mut len, mut from) = match received {
            Ok(Ok(received)) => received,
            Ok(Err(_)) => {
                // Includes Windows WSAECONNRESET; back off to avoid spinning
                // on a persistently failing socket until inactivity expires.
                tokio::time::sleep(Duration::from_millis(1)).await;
                continue;
            }
            Err(_) => continue,
        };
        // Pin8 replays the pending-login queue before the send loop runs again,
        // so AgentThrottle is applied before CompleteMovement's land pass drains.
        // One pass stops after a full inbox. The outer loop then runs
        // maintenance and can observe CircuitStop, instead of a busy endpoint
        // holding pings, resends, acks and the land and task drains.
        let mut drain_budget = INBOX_CAP;
        loop {
            if len > MAX_DATAGRAM {
                ferroan_diag::refuse(
                    UDP_DATAGRAM,
                    Kind::Hard,
                    MAX_DATAGRAM as u64,
                    len as u64,
                    "udp",
                );
                ferroan_diag::log_malformed("udp", &buf[..len], "datagram exceeds udp.datagram");
            } else if let Ok(packet) = packet::parse_packet(&buf[..len]) {
                if state.peer.is_some_and(|peer| peer != from) && packet.id == UseCircuitCode::ID {
                    if state.retarget_child(sock, from, &expect, &packet).await? {
                        break;
                    }
                    // Store before the ACK so a test that waits for the ACK can already
                    // see the datagram queued for the replacement serve.
                    if let Some(slot) = extra.pending {
                        // INFALLIBLE: the pending slot is locked only to push or take one datagram.
                        #[allow(clippy::unwrap_used)]
                        {
                            *slot.lock().unwrap() = Some((from, buf[..len].to_vec()));
                        }
                    }
                    State::immediate_ack(sock, from, packet.sequence).await;
                    break;
                }
                if state.handle(sock, from, &expect, &packet, len).await? {
                    return Ok(());
                }
            }
            drain_budget = drain_budget.saturating_sub(1);
            if drain_budget == 0 {
                break;
            }
            match sock.try_recv_from(&mut buf)? {
                Some(next) => {
                    len = next.0;
                    from = next.1;
                }
                None => break,
            }
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        self.set_unacked_gauge(0);
    }
}

#[cfg(test)]
#[path = "circuit_root_tests.rs"]
mod root_tests;

#[cfg(test)]
#[path = "circuit_timing_tests.rs"]
mod timing_tests;

#[cfg(test)]
#[path = "circuit_tests.rs"]
mod regression_tests;

#[cfg(test)]
mod derez_collect_tests {
    use super::collect_derez;
    use std::collections::{HashMap, HashSet};
    use std::sync::Mutex;
    use uuid::Uuid;

    /// `refuse_hits` reads the `udp.derez-transactions` counter, which lives
    /// in `ferroan_diag`'s process-global state - one `OnceLock<Mutex<State>>`
    /// shared by every test in this binary - and `cargo test` runs a binary's
    /// tests on parallel threads. The fuzz test below drives `collect_derez`
    /// past the cap and so raises that counter while the cap test reads it
    /// around its own single refusal; a refusal from the fuzz landing between
    /// two of those reads reddens the cap test on any runner busy enough to
    /// interleave them (PR #675's CI leg went red exactly there). The two
    /// tests that touch the counter hold this lock for their whole bodies,
    /// the way the groups bound probes serialise on `BOUNDS_SERIAL`
    /// (`crates/ferroan-services/src/groups/tests.rs`), so no sibling can
    /// land a refusal between two reads. The crate's other tests never reach
    /// the guard: the only other test that feeds `DeRezObject` packets through
    /// the production caller keeps at most one transaction pending, under the
    /// cap of eight, so the guard never fires for it.
    static DEREZ_SERIAL: Mutex<()> = Mutex::new(());

    /// Takes [`DEREZ_SERIAL`], surviving a sibling's panic: a run that already
    /// has a failure reports that failure, not a poison error here.
    fn lock_derez_serial() -> std::sync::MutexGuard<'static, ()> {
        DEREZ_SERIAL
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    #[test]
    fn a_split_delete_waits_until_every_packet_and_ignores_a_repeat() {
        let transaction = Uuid::from_u128(7);
        let mut pending = HashMap::new();
        assert!(collect_derez(&mut pending, transaction, 3, 0, vec![1]).is_none());
        assert!(collect_derez(&mut pending, transaction, 3, 0, vec![9]).is_none());
        assert_eq!(pending[&transaction].ids, vec![1]);
        // The completing packet's count is the one that finishes the set.
        let ids = collect_derez(&mut pending, transaction, 2, 1, vec![2, 3]).unwrap();
        assert_eq!(ids, vec![1, 2, 3]);
        assert!(pending.is_empty());
        assert_eq!(
            collect_derez(&mut pending, transaction, 1, 0, vec![4]).unwrap(),
            vec![4]
        );
    }

    fn refuse_hits() -> u64 {
        let prefix =
            "ferroan_limit_hits_total{limit=\"udp.derez-transactions\",action=\"refuse\"} ";
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// A ninth unfinished transaction is refused. An open one still finishes,
    /// a repeated packet number is not a new transaction, and a single packet
    /// never enters the map.
    #[test]
    fn a_new_derez_transaction_past_the_cap_is_refused() {
        // Serialised against the fuzz test below; see DEREZ_SERIAL.
        let _serial = lock_derez_serial();
        let before = refuse_hits();
        let mut pending = HashMap::new();
        for n in 0..super::MAX_DEREZ_TRANSACTIONS {
            let id = Uuid::from_u128(n as u128);
            assert!(collect_derez(&mut pending, id, 2, 0, vec![n as u32]).is_none());
        }
        assert_eq!(pending.len(), super::MAX_DEREZ_TRANSACTIONS);
        assert_eq!(refuse_hits(), before);
        let extra = Uuid::from_u128(100);
        assert!(collect_derez(&mut pending, extra, 2, 0, vec![9]).is_none());
        assert!(!pending.contains_key(&extra));
        assert_eq!(pending.len(), super::MAX_DEREZ_TRANSACTIONS);
        assert_eq!(refuse_hits(), before + 1);
        let open = Uuid::from_u128(0);
        assert!(collect_derez(&mut pending, open, 2, 0, vec![99]).is_none());
        assert_eq!(refuse_hits(), before + 1);
        assert_eq!(pending[&open].ids, vec![0]);
        let ids = collect_derez(&mut pending, open, 2, 1, vec![1]).unwrap();
        assert_eq!(ids, vec![0, 1]);
        assert_eq!(pending.len(), super::MAX_DEREZ_TRANSACTIONS - 1);
        assert!(collect_derez(&mut pending, extra, 2, 0, vec![9]).is_none());
        assert!(pending.contains_key(&extra));
        assert_eq!(refuse_hits(), before + 1);
        assert_eq!(
            collect_derez(&mut pending, Uuid::from_u128(200), 1, 0, vec![4]).unwrap(),
            vec![4]
        );
        assert!(!pending.contains_key(&Uuid::from_u128(200)));
        assert_eq!(pending.len(), super::MAX_DEREZ_TRANSACTIONS);
    }

    /// splitmix64, the generator the other fuzz rounds use: seeded once, so
    /// every run replays the same packet sequence and a finding names its
    /// iteration.
    struct FuzzRng(u64);

    impl FuzzRng {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }

        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }

        fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
            &items[self.below(items.len())]
        }
    }

    /// `HandlerDeRezObject` (`LLClientView.cs` 9218–9276 at Pin10) as a model:
    /// a count above 1 collects by transaction, ignores a repeated packet
    /// number, and answers only when the count has all arrived; a count of 0
    /// or 1 answers at once. The one deliberate difference is Ferroan's
    /// documented bound: a new transaction past `MAX_DEREZ_TRANSACTIONS` is
    /// refused and not stored (`udp.derez-transactions`), while the pin keeps
    /// every unfinished transaction for the life of the circuit.
    struct PinModel {
        entries: HashMap<Uuid, (HashSet<u8>, Vec<u32>)>,
    }

    impl PinModel {
        fn step(
            &mut self,
            transaction: Uuid,
            count: u8,
            number: u8,
            ids: Vec<u32>,
        ) -> Option<Vec<u32>> {
            if count <= 1 {
                return Some(ids);
            }
            if !self.entries.contains_key(&transaction)
                && self.entries.len() >= super::MAX_DEREZ_TRANSACTIONS
            {
                return None;
            }
            let entry = self.entries.entry(transaction).or_default();
            if !entry.0.insert(number) {
                return None;
            }
            entry.1.extend_from_slice(&ids);
            if entry.0.len() >= usize::from(count) {
                self.entries.remove(&transaction).map(|(_, done)| done)
            } else {
                None
            }
        }
    }

    /// Seeded fuzz (Q579): adversarial `DeRezObject` sequences through the
    /// collector. Every packet draws a transaction from a twelve-id pool (so
    /// transactions collide, complete and reopen), a `PacketCount` of 0..=255
    /// and a `PacketNumber` of 0..=255 as the packet's own bytes carry, and a
    /// list of at most 1024 ids — over what a 4096-byte datagram can hold
    /// ((4096 − the 6-byte header, the 2-byte message number, the 32-byte
    /// `AgentData` and the 51-byte `AgentBlock`) / 4 = 1001 `ObjectDataBlock`s,
    /// rounded up), because the collector never sees the datagram bound itself
    /// and the bound it lives under is compositional. The pin model receives
    /// the same sequence and must agree at every step — the completion
    /// answer, and, entry by entry, what the collector stores: which
    /// transactions are held, their distinct packet numbers, and their
    /// accumulated ids in arrival order; after every step the collector's
    /// own bounds are asserted: at most
    /// `MAX_DEREZ_TRANSACTIONS` entries, and at most
    /// `MAX_DEREZ_TRANSACTIONS × 256 × 1024` ids held across them.
    #[test]
    fn the_collector_matches_the_pin_and_stays_bounded_on_fuzzed_sequences() {
        // Serialised against the cap test above; see DEREZ_SERIAL.
        let _serial = lock_derez_serial();
        let mut rng = FuzzRng(0x0579_0000_0000_0003);
        let transactions: Vec<Uuid> = (0..12u128).map(|n| Uuid::from_u128(n + 1)).collect();
        let mut pending = HashMap::new();
        let mut model = PinModel {
            entries: HashMap::new(),
        };
        let held_ceiling = super::MAX_DEREZ_TRANSACTIONS * 256 * 1024;
        for iteration in 0..10_000usize {
            let transaction = *rng.pick(&transactions);
            let count = rng.below(256) as u8;
            let number = rng.below(256) as u8;
            let id_count = rng.below(1025);
            let ids: Vec<u32> = (0..id_count).map(|_| rng.next() as u32).collect();
            let got = collect_derez(&mut pending, transaction, count, number, ids.clone());
            let want = model.step(transaction, count, number, ids);
            assert_eq!(got, want, "iteration {iteration}");
            // The stored state agrees with the model entry by entry, as the
            // doc above promises: the answer alone would not catch a stored
            // divergence — a repeated packet's ids appended, a refused
            // transaction kept, a completion that left the entry behind —
            // that no later answer would reveal.
            assert_eq!(
                pending.len(),
                model.entries.len(),
                "iteration {iteration}: held transaction count"
            );
            for (id, held) in &pending {
                let expected = model.entries.get(id).unwrap_or_else(|| {
                    panic!("iteration {iteration}: the collector holds {id}, the model dropped it")
                });
                assert_eq!(
                    &held.seen, &expected.0,
                    "iteration {iteration}: {id} packet numbers"
                );
                assert_eq!(
                    &held.ids, &expected.1,
                    "iteration {iteration}: {id} accumulated ids"
                );
            }
            for id in model.entries.keys() {
                assert!(
                    pending.contains_key(id),
                    "iteration {iteration}: the model holds {id}, the collector dropped it"
                );
            }
            assert!(
                pending.len() <= super::MAX_DEREZ_TRANSACTIONS,
                "iteration {iteration}: {} transactions held",
                pending.len()
            );
            let held: usize = pending.values().map(|entry| entry.ids.len()).sum();
            assert!(
                held <= held_ceiling,
                "iteration {iteration}: {held} ids held across the transactions"
            );
        }
    }
}

/// A viewer seated before `UseCircuitCode`, so object chat is this circuit's
/// first reliable datagram. The seat is created immediately. [`SeatedSend::datagrams`]
/// moves that seat into the serve loop, which sends `ViewerBound::Chat` with
/// [`State::send_message`].
#[cfg(test)]
pub(crate) struct SeatedSend {
    io: Arc<ChatIo>,
    peer: SocketAddr,
    seat: Option<ChatSeat>,
    viewer: Uuid,
}

#[cfg(test)]
struct ChatIo {
    peer: SocketAddr,
    sent: Mutex<Vec<Vec<u8>>>,
}

#[cfg(test)]
impl DatagramIo for ChatIo {
    async fn recv_from(&self, _buf: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
        std::future::pending().await
    }

    async fn send_to(&self, buf: &[u8], to: SocketAddr) -> io::Result<usize> {
        if to != self.peer {
            return Err(io::Error::from(io::ErrorKind::AddrNotAvailable));
        }
        self.sent
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(buf.to_vec());
        Ok(buf.len())
    }
}

#[cfg(test)]
impl SeatedSend {
    pub(crate) fn prepare(hub: &RegionChat, viewer: Uuid, name: &str) -> Self {
        let peer = "127.0.0.1:9000".parse().unwrap_or_else(|_| {
            panic!("the object-say viewer address is a fixed loopback endpoint");
        });
        Self {
            io: Arc::new(ChatIo {
                peer,
                sent: Mutex::new(Vec::new()),
            }),
            peer,
            seat: Some(hub.seat(viewer, name.to_owned())),
            viewer,
        }
    }

    /// Run the serve until it has sent a `ChatFromSimulator` for every message
    /// already queued on the seat, and return every `ChatFromSimulator`
    /// datagram it sent, in send order. The queue length is read before the
    /// seat moves into the serve, so the count is the whole delivery. A short
    /// settle after that count still collects anything the serve adds.
    pub(crate) async fn datagrams(mut self) -> Vec<Vec<u8>> {
        let Some(seat) = self.seat.take() else {
            panic!("the seated viewer was already taken");
        };
        let queued = seat.rx.len();
        let io = Arc::clone(&self.io);
        let peer = self.peer;
        let viewer = self.viewer;
        let task = tokio::spawn(async move {
            let _ = serve_socket_reporting(
                io.as_ref(),
                CircuitExpect {
                    agent_id: viewer,
                    session_id: Uuid::nil(),
                    generation: Uuid::nil(),
                    circuit_code: 1,
                    region_id: Uuid::nil(),
                },
                HandshakeConfig::for_region(Uuid::nil()),
                ArrivalConfig::default(),
                CircuitTiming::default(),
                None,
                SceneThrottle::stock(),
                ServeExtra {
                    root_arrival: None,
                    connected: None,
                    pending: None,
                    stop: None,
                    chat: None,
                    login_scene: None,
                    outfit: OutfitWindow::default(),
                    names: None,
                    world_map: None,
                    groups_module: false,
                    presence_module: true,
                    caps: None,
                    teleport_hub: None,
                    home: None,
                    name: None,
                    landmark: None,
                    landmark_asset: None,
                    region_handle: None,
                    throttles: None,
                    peers: None,
                    seated: Some(SeatedViewer { peer, seat }),
                },
            )
            .await;
        });
        let start = Instant::now();
        while self.io.chat_bytes().len() < queued {
            if start.elapsed() > Duration::from_secs(2) {
                task.abort();
                panic!("the circuit did not send ChatFromSimulator for every queued message");
            }
            tokio::task::yield_now().await;
        }
        for _ in 0..64 {
            tokio::task::yield_now().await;
        }
        task.abort();
        self.io.chat_bytes()
    }
}

#[cfg(test)]
impl ChatIo {
    fn chat_bytes(&self) -> Vec<Vec<u8>> {
        self.sent
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .iter()
            .filter(|bytes| {
                ferroan_protocol::parse_packet(bytes)
                    .is_ok_and(|packet| packet.id == ferroan_protocol::msgs::ChatFromSimulator::ID)
            })
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::net::SocketAddr;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use ferroan_protocol::msgs::{
        ChatFromSimulator, ChatFromViewer, CompletePingCheck, LogoutReply, LogoutRequest,
        PacketAck, RegionHandshake, StartPingCheck, UseCircuitCode,
    };
    use ferroan_protocol::{Msg, PacketFlags, build_packet, field_str, parse_packet, str_field};
    use tokio::net::UdpSocket;
    use uuid::Uuid;

    use super::{
        CircuitExpect, CircuitServer, LOGIN_DRAW_DISTANCE, LOGIN_ROTATION, LoginPose, SceneCall,
        SceneMove, SceneReply,
    };

    fn expect_agent() -> CircuitExpect {
        CircuitExpect {
            agent_id: Uuid::from_u128(1),
            session_id: Uuid::from_u128(2),
            generation: Uuid::nil(),
            circuit_code: 42,
            region_id: Uuid::from_u128(9),
        }
    }

    fn use_circuit(agent: u128, session: u128, code: u32) -> UseCircuitCode {
        let mut message = UseCircuitCode::default();
        message.circuit_code.code = code;
        message.circuit_code.id = Uuid::from_u128(agent);
        message.circuit_code.session_id = Uuid::from_u128(session);
        message
    }

    async fn send<M: Msg>(sock: &UdpSocket, to: SocketAddr, seq: u32, message: &M, reliable: bool) {
        let mut bytes = Vec::new();
        build_packet(message, seq, reliable, false, &[], &mut bytes).unwrap();
        sock.send_to(&bytes, to).await.unwrap();
    }

    /// Waits out `at` measured from `asked` rather than from the call before
    /// it, so a test that spends seconds on one circuit's arithmetic reads each
    /// step as an offset from the first packet it sent.
    async fn sleep_until(asked: Instant, at: Duration) {
        let left = at.saturating_sub(asked.elapsed());
        if !left.is_zero() {
            tokio::time::sleep(left).await;
        }
    }

    async fn recv(
        sock: &UdpSocket,
        buf: &mut [u8],
        budget: Duration,
    ) -> Option<ferroan_protocol::IncomingPacket> {
        let Ok(Ok((len, _))) = tokio::time::timeout(budget, sock.recv_from(buf)).await else {
            return None;
        };
        parse_packet(&buf[..len]).ok()
    }

    #[tokio::test]
    async fn the_bot_completes_the_handshake_and_logs_out() {
        let server = CircuitServer::bind().await.unwrap();
        let addr = server.local_addr().unwrap();
        let expect = expect_agent();
        let running =
            tokio::spawn(async move { server.serve_one(expect, Duration::from_secs(20)).await });
        let http = ferroan_bot::login::http_client().unwrap();
        let mut session = ferroan_bot::Session::connect(
            addr,
            ferroan_bot::Agent {
                agent_id: expect.agent_id,
                session_id: expect.session_id,
                circuit_code: expect.circuit_code,
            },
        )
        .await
        .unwrap();
        session
            .run_until_ready(&http, "", Duration::from_secs(8))
            .await
            .unwrap();
        assert_eq!(session.region_id(), Some(expect.region_id));
        session.logout(Duration::from_secs(8)).await.unwrap();
        running.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn two_viewers_complete_the_handshake_together() {
        let server = CircuitServer::bind().await.unwrap();
        let addr = server.local_addr().unwrap();
        let first = expect_agent();
        let second = CircuitExpect {
            agent_id: Uuid::from_u128(3),
            session_id: Uuid::from_u128(4),
            generation: Uuid::nil(),
            circuit_code: 43,
            region_id: first.region_id,
        };
        let left_server = server.clone();
        let right_server = server.clone();
        let left_task =
            tokio::spawn(
                async move { left_server.serve_one(first, Duration::from_secs(20)).await },
            );
        let right_task = tokio::spawn(async move {
            right_server
                .serve_one(second, Duration::from_secs(20))
                .await
        });
        let http = ferroan_bot::login::http_client().unwrap();
        let mut left = ferroan_bot::Session::connect(
            addr,
            ferroan_bot::Agent {
                agent_id: first.agent_id,
                session_id: first.session_id,
                circuit_code: first.circuit_code,
            },
        )
        .await
        .unwrap();
        let mut right = ferroan_bot::Session::connect(
            addr,
            ferroan_bot::Agent {
                agent_id: second.agent_id,
                session_id: second.session_id,
                circuit_code: second.circuit_code,
            },
        )
        .await
        .unwrap();
        let (left_ready, right_ready) = tokio::join!(
            left.run_until_ready(&http, "", Duration::from_secs(8)),
            right.run_until_ready(&http, "", Duration::from_secs(8)),
        );
        left_ready.unwrap();
        right_ready.unwrap();
        assert_eq!(left.region_id(), Some(first.region_id));
        assert_eq!(right.region_id(), Some(second.region_id));
        let (left_out, right_out) = tokio::join!(
            left.logout(Duration::from_secs(8)),
            right.logout(Duration::from_secs(8)),
        );
        left_out.unwrap();
        right_out.unwrap();
        left_task.await.unwrap().unwrap();
        right_task.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn a_refused_agent_gets_no_handshake_and_a_ping_is_answered() {
        let server = CircuitServer::bind().await.unwrap();
        let addr = server.local_addr().unwrap();
        let expect = expect_agent();
        let running =
            tokio::spawn(async move { server.serve_one(expect, Duration::from_secs(4)).await });

        let stranger = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&stranger, addr, 1, &use_circuit(99, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(350) {
            if let Some(packet) = recv(&stranger, &mut buf, Duration::from_millis(50)).await {
                assert_ne!(
                    packet.id,
                    RegionHandshake::ID,
                    "refused agent was handed a region"
                );
            }
        }

        let viewer = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&viewer, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut handshake = None;
        let start = Instant::now();
        while handshake.is_none() && start.elapsed() < Duration::from_secs(2) {
            let Some(packet) = recv(&viewer, &mut buf, Duration::from_millis(200)).await else {
                continue;
            };
            if packet.id == RegionHandshake::ID {
                handshake = Some(packet);
            }
        }
        let handshake = handshake.expect("RegionHandshake");
        assert!(handshake.reliable());
        let decoded = handshake.decode::<RegionHandshake>().unwrap();
        assert_eq!(decoded.region_info2.region_id, Uuid::from_u128(9));
        assert_eq!(decoded.region_info3.cpu_class_id, 9);
        assert_eq!(decoded.region_info3.cpu_ratio, 1);

        let mut ping = StartPingCheck::default();
        ping.ping_id.ping_id = 11;
        ping.ping_id.oldest_unacked = 1;
        send(&viewer, addr, 2, &ping, false).await;
        let mut pong = None;
        let start = Instant::now();
        while pong.is_none() && start.elapsed() < Duration::from_secs(2) {
            let Some(packet) = recv(&viewer, &mut buf, Duration::from_millis(200)).await else {
                continue;
            };
            if packet.id == CompletePingCheck::ID {
                pong = Some(packet);
            }
        }
        let pong = pong
            .expect("CompletePingCheck")
            .decode::<CompletePingCheck>()
            .unwrap();
        assert_eq!(pong.ping_id.ping_id, 11);

        let mut request = LogoutRequest::default();
        request.agent_data.agent_id = Uuid::from_u128(1);
        request.agent_data.session_id = Uuid::from_u128(2);
        send(&viewer, addr, 3, &request, true).await;
        let mut reply = None;
        let start = Instant::now();
        while reply.is_none() && start.elapsed() < Duration::from_secs(2) {
            let Some(packet) = recv(&viewer, &mut buf, Duration::from_millis(200)).await else {
                continue;
            };
            if packet.id == LogoutReply::ID {
                reply = Some(packet);
            }
        }
        let reply = reply.expect("LogoutReply").decode::<LogoutReply>().unwrap();
        assert_eq!(reply.agent_data.agent_id, Uuid::from_u128(1));
        assert_eq!(reply.agent_data.session_id, Uuid::from_u128(2));
        assert_eq!(reply.inventory_data.len(), 1);
        assert_eq!(reply.inventory_data[0].item_id, Uuid::nil());
        running.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn a_channel_zero_say_is_reliable_and_heard_by_both_viewers() {
        let server = CircuitServer::bind().await.unwrap();
        server.enable_chat();
        let poses = Arc::new(Mutex::new(HashMap::<Uuid, [f32; 3]>::new()));
        let store = Arc::clone(&poses);
        server.set_login_scene(Arc::new(move |agent, call| {
            let mut poses = store.lock().unwrap_or_else(|poison| poison.into_inner());
            let result: crate::circuit::SceneResult = match call {
                SceneCall::Pose(pose, _) => {
                    poses.insert(agent, pose.position);
                    Ok(SceneReply::Pose(pose))
                }
                SceneCall::Complete(crate::return_hop::ReturnPose { position, .. }) => {
                    poses.insert(agent, position);
                    Ok(SceneReply::Pose(LoginPose {
                        position,
                        rotation: LOGIN_ROTATION,
                        velocity: [0.0, 0.0, 0.0],
                        control_flags: 0,
                        draw_distance: LOGIN_DRAW_DISTANCE,
                    }))
                }
                SceneCall::TeleportLureRequest { .. } => Ok(SceneReply::Applied),
                // Q921: a test scene has no profile service, and the pin's
                // `HandleUserInfoRequest` answers `(false, true, "")` past a
                // registered module rather than nothing. `Missing` here stands for
                // the region's own answer, which `user_preferences.rs` gives.
                SceneCall::UserInfoRequest => Ok(SceneReply::Missing),
                // Q921: the (174) `AvatarPropertiesUpdate`, which a test scene has no
                // profile service for. `Missing` stands for the region's own answer, which
                // `avatar_properties.rs` gives past its `subscribed()` gate.
                SceneCall::AvatarPropertiesUpdate(_) => Ok(SceneReply::Missing),
                // Q921: the (43) `ClassifiedInfoRequest`, which a test scene has no
                // profile service for. `Missing` stands for the region's own answer,
                // which `classified_info.rs` gives past its `subscribed()` gate.
                SceneCall::ClassifiedInfoRequest(_) => Ok(SceneReply::Missing),
                SceneCall::Teleport(request) => {
                    poses.insert(agent, request.position);
                    Ok(SceneReply::Moved(SceneMove {
                        position: request.position,
                        look_at: request.look_at,
                        flags: request.flags,
                    }))
                }
                SceneCall::AgentUpdate(_)
                | SceneCall::InventoryOffer(_)
                | SceneCall::InventoryResponse(_)
                | SceneCall::InventoryMove(_)
                | SceneCall::InventoryRemove(_)
                | SceneCall::InventoryCreate(_)
                | SceneCall::InventoryFolder(_)
                | SceneCall::InventoryUpdate(_)
                | SceneCall::InventoryCopy(_)
                | SceneCall::InventoryLink(_)
                | SceneCall::ActivateGestures(_)
                | SceneCall::DeactivateGestures(_)
                | SceneCall::AlwaysRun(_)
                | SceneCall::InTransit(_, _)
                | SceneCall::ActiveGroup(_)
                | SceneCall::AgentAnimation(_)
                | SceneCall::SetAppearance(_)
                | SceneCall::NowWearing(_)
                | SceneCall::HandshakeReply(_)
                | SceneCall::InitialLand
                | SceneCall::ParcelRequest(_)
                | SceneCall::PropertiesFamily { .. }
                | SceneCall::ObjectSelect(_)
                | SceneCall::DeRezDelete { .. }
                | SceneCall::DeRezTake { .. }
                | SceneCall::Objects(_)
                | SceneCall::ObjectAdd(_)
                | SceneCall::RezObject(_)
                | SceneCall::ObjectName(_)
                | SceneCall::ObjectDescription(_)
                | SceneCall::ObjectSaleInfo(_)
                | SceneCall::ObjectBuy { .. }
                | SceneCall::ParcelPropertiesUpdate { .. }
                | SceneCall::ParcelSetOtherCleanTime { .. }
                | SceneCall::ParcelDwellRequest { .. }
                | SceneCall::ParcelDivide { .. }
                | SceneCall::ParcelJoin { .. }
                | SceneCall::ParcelInfoRequest(_)
                | SceneCall::ParcelReturnObjects { .. }
                | SceneCall::ParcelRelease { .. }
                | SceneCall::ParcelReclaim { .. }
                | SceneCall::ParcelDeedToGroup { .. }
                | SceneCall::ParcelAccessRequest { .. }
                | SceneCall::ParcelAccessUpdate { .. }
                | SceneCall::ParcelBuyPass { .. }
                | SceneCall::SetHome { .. }
                | SceneCall::ModifyTerrain(_)
                | SceneCall::ParcelSelectObjects { .. }
                | SceneCall::ParcelGodForceOwner { .. }
                | SceneCall::ParcelGodMark { .. }
                | SceneCall::ParcelObjectOwners { .. }
                | SceneCall::RezSingleAttachmentFromInv(_, _)
                | SceneCall::RezMultipleAttachmentsFromInv(_)
                | SceneCall::ParcelFreeze { .. }
                | SceneCall::ParcelEject { .. }
                | SceneCall::ObjectAttach { .. }
                | SceneCall::ObjectDeselect(_)
                | SceneCall::ObjectDrop(_)
                | SceneCall::ObjectDetach(_)
                | SceneCall::DetachAttachmentIntoInv(_)
                | SceneCall::MultipleObjectUpdate(_)
                | SceneCall::PrimAppearance(_)
                | SceneCall::PrimFlags(_)
                | SceneCall::PrimPermissions(_)
                | SceneCall::ObjectLink { .. }
                | SceneCall::ObjectDelink(_)
                | SceneCall::ObjectGrab { .. }
                | SceneCall::ObjectGrabUpdate { .. }
                | SceneCall::ObjectDeGrab { .. }
                | SceneCall::ObjectSpinStart { .. }
                | SceneCall::ObjectSpinUpdate { .. }
                | SceneCall::ObjectSpinStop { .. }
                | SceneCall::EconomyDataRequest
                | SceneCall::MoneyBalance { .. }
                | SceneCall::RequestPayPrice { .. }
                | SceneCall::SitRequest { .. }
                | SceneCall::AgentSit
                | SceneCall::ObjectDuplicate { .. }
                | SceneCall::ObjectOwner { .. }
                | SceneCall::ParcelBuy(_)
                | SceneCall::SetRegionInfo(_)
                | SceneCall::SetTerrainTextures(_)
                | SceneCall::SetTerrainHeights(_)
                | SceneCall::SetRegionTerrain(_)
                | SceneCall::RefreshMapVisibility
                | SceneCall::ChangeEstateCovenant(_)
                | SceneCall::EstateCovenantRequest
                | SceneCall::RequestRegionInfo
                // Q858's god toggle is a post with no answer too: the pin's
                // delegate returns void and the viewer's reply is the (258)
                // the frame puts on this client's feed.
                | SceneCall::RequestGodlikePowers { .. }
                | SceneCall::SetRegionDebug(_)
                | SceneCall::CommitEstateTerrainTexture
                | SceneCall::EstateAccessDelta(_)
                | SceneCall::EstateExperienceDelta(..)
                | SceneCall::BakeTerrain
                | SceneCall::RequestTerrain(_)
                | SceneCall::UploadTerrain(_)
                | SceneCall::SoundTrigger { .. }
                | SceneCall::EstateInfoRequest { .. }
                | SceneCall::SimulatorBlueBox(_)
                | SceneCall::EstateBlueBox(_)
                | SceneCall::XferRequest { .. }
                | SceneCall::XferConfirm { .. }
                | SceneCall::XferAbort { .. }
                | SceneCall::XferUploadPacket { .. }
                // Q856's task-inventory request is a post with no answer too: the
                // reply is a `ReplyTaskInventory` packet the region sends to the
                // viewer that asked.
                | SceneCall::RequestTaskInventory { .. }
                // Q915's task-inventory move is a post with no answer too: the
                // reply is the `UpdateCreateInventoryItem` the inventory
                // service's add owes the mover, and it comes back on the feed.
                | SceneCall::MoveTaskInventory { .. }
                // Q939's asset transfer is a post with no answer too: the reply
                // is a `TransferInfo` and one or more `TransferPacket`s the
                // region sends to the viewer that asked, or silence, and the
                // (155) abort's handler is empty at the pin so its post answers
                // nothing either way.
                | SceneCall::TransferRequest { .. }
                | SceneCall::TransferAbort { .. }
                // Q897's `RezScript` is one as well: the pin's delegate returns
                // void and the viewer's reply is the `SendPropertiesToClient` the
                // region puts on this client's feed when the script landed.
                | SceneCall::RezScript(_)
                // Q938's task-inventory delete is a post with no answer too: the
                // reply is the `UpdateCreateInventoryItem` the inventory
                // service's add owes the remover, and it comes back on the feed.
                | SceneCall::RemoveTaskInventory { .. }
                // Q809's permission answer is a post with no answer, like the
                // five above it.
                | SceneCall::ScriptAnswer { .. }
                // Q753's group chat session dialogs are posts too: the module
                // answers them on the event queue, not with a scene reply.
                | SceneCall::GroupChat(_)
                // Q943's private messages are posts too: the module's only reply
                // is a packet the sender's own feed carries, and it comes back on
                // the feed and not as this answer.
                | SceneCall::PrivateMessage(_)
                // Q942's group notice is a post with no answer either: the
                // create path stores a row and sends the members who accept
                // notices, and the sender's own outcome is an alert or nothing
                // (`GroupsModule.cs` 436, 442, 482, 491 and the three silent
                // returns at 430, 448 and 475), never a reply to this packet.
                | SceneCall::GroupNoticeSend(_)
                // Q771's accept and decline are the same kind of post: the two
                // arms at `GroupsModule.cs` 535-587 and 589-648 return void,
                // and what the viewer reads back is the create-update at 586 or
                // 643 and the refusal alert at 582, all three put on this
                // client's feed by the frame rather than answered here.
                | SceneCall::GroupNoticeAttachment(_)
                | SceneCall::EstateChangeInfo(_)
                // Q726's estate commands answer Applied too: the restart is the
                // pin's void delegate, and the home and kick raises answer
                // Applied whether the gate refused or the raise ran.
                | SceneCall::EstateRestart(_)
                | SceneCall::EstateTeleportHomeOne { .. }
                | SceneCall::EstateTeleportHomeAll
                // Q743's telehub command is a post with no answer either: the
                // pin's delegate returns void, and the viewer's reply is the
                // `TelehubInfo` packet the frame puts on this client's feed.
                | SceneCall::Telehub(_) => Ok(SceneReply::Applied),
                SceneCall::AgentDataUpdateRequest => Ok(SceneReply::Missing),
                SceneCall::ActivateGroup(_)
                | SceneCall::GroupNames(_)
                | SceneCall::GroupMembers(_)
                | SceneCall::GroupProfile(_)
                | SceneCall::GroupTitles(_)
                | SceneCall::GroupNoticesList(_)
                | SceneCall::GroupNotice(_) => Ok(SceneReply::Missing),
                // Q860's (261) generic messages are answered by the profiles
                // module, not by a scene, so this pose stub answers them the way
                // the region's bridge answers with the connector unregistered.
                SceneCall::GenericMessage { .. } => Ok(SceneReply::Missing),
                // Q861's four profile writes belong to the same module and the
                // same connector, and the stub holds no profile record for any
                // of them, so the same answer stands.
                SceneCall::AvatarNotesUpdate(_)
                | SceneCall::ClassifiedDelete(_)
                | SceneCall::PickDelete(_)
                | SceneCall::UpdateUserInfo(_) => Ok(SceneReply::Missing),
                // Q866's five group finance and vote requests answer Missing
                // too: the pin's five handlers invoke events no module
                // subscribes at Pin10, and this stub answers them the way the
                // region's own arm does — no record, no reply.
                SceneCall::GroupAccountSummary(_)
                | SceneCall::GroupAccountDetails { .. }
                | SceneCall::GroupAccountTransactions { .. }
                | SceneCall::GroupActiveProposals { .. }
                | SceneCall::GroupVoteHistory { .. } => Ok(SceneReply::Missing),
                // A post like the five above, and one the circuit makes on the
                // frame between the two packets an activate answers with.
                SceneCall::GroupTitle(_) => Ok(SceneReply::Applied),
                // Q862's `GenericMessage` door is not this stub's to answer: it
                // holds poses and builds no presence connector, so it answers the
                // way a region whose presence module is off answers — no record,
                // no reply, and nothing to the viewer.
                SceneCall::RequestOnlineNotification(_) => Ok(SceneReply::Missing),
                SceneCall::Departure => Ok(SceneReply::Departure(crate::circuit::SceneDeparture {
                    flying: false,
                    pose: crate::source_hop::HopPose::default(),
                    attachments: Vec::new(),
                })),
                SceneCall::Arrive(pose, _) => {
                    let position = *poses.entry(agent).or_insert(pose.position);
                    Ok(SceneReply::Pose(LoginPose { position, ..pose }))
                }
                // Q914's three friendship doors. This stub has no friends
                // connector, so they answer with nothing, the shape a region
                // whose `[FriendsService]` names no URI answers with.
                SceneCall::FriendshipOffer(_)
                | SceneCall::FriendshipAccept { .. }
                | SceneCall::FriendshipDecline { .. } => Ok(SceneReply::Missing),
                SceneCall::Read => match poses.get(&agent).copied() {
                    Some(position) => Ok(SceneReply::Pose(LoginPose {
                        position,
                        rotation: LOGIN_ROTATION,
                        velocity: [0.0, 0.0, 0.0],
                        control_flags: 0,
                        draw_distance: LOGIN_DRAW_DISTANCE,
                    })),
                    None => Ok(SceneReply::Missing),
                },
                // Q836's viewer chat answers the poses this stub holds; its
                // listen half is the frame's and not a scene's.
                SceneCall::Places(ids) | SceneCall::ViewerChat(_, ids) => {
                    let places = ids
                        .into_iter()
                        .filter_map(|id| poses.get(&id).copied().map(|position| (id, position)))
                        .collect();
                    Ok(SceneReply::Places(places))
                }
                // Q846's three script-control calls are one post and no
                // answer, so the stub gives the applied reply the region's own
                // `queued` gives a post that took.
                SceneCall::GetScriptRunning { .. }
                | SceneCall::SetScriptRunning { .. }
                | SceneCall::ScriptReset { .. } => Ok(SceneReply::Applied),
                // Q885's (169) is the frame's, and this stub holds poses and no
                // presences: it answers the way a region whose scene holds no such
                // bot answers, and the arm sends nothing.
                SceneCall::AvatarProperties { .. } => Ok(SceneReply::Missing),
                // Q920's (26) reads the account service and the name cache and not
                // the frame, and this stub holds neither, so it answers the way a
                // region with no account service answers: the empty list, which the
                // pin still sends as one 43-byte (28) (`UserManagementModule.cs`
                // 278-279, `LLClientView.cs` 3106-3112 at Pin10
                // `7dbaf74dd6d4c520d31875b7e37a31fade29323a`).
                SceneCall::AvatarPicker { .. } => Ok(SceneReply::AvatarPicker(Vec::new())),
                // Q759's three group writes. No packet this stub's circuits post
                // reaches them; the arm answers what the region's own fall-through
                // answers a group call it does not route.
                SceneCall::CreateGroup { .. }
                | SceneCall::UpdateGroupInfo { .. }
                | SceneCall::SetGroupAcceptNotices { .. } => Ok(SceneReply::Missing),
                // Q930's Release Keys is one post and no answer, as the region's
                // own `queued` gives a post that took, and this stub holds no
                // presence for the frame to act on either way.
                SceneCall::ForceScriptControlRelease => Ok(SceneReply::Applied),
                // Q865's `ViewerEffect` is the frame's walk and not this
                // stub's poses: the pin's `ProcessViewerEffect`
                // (`Scene.PacketHandlers.cs` 493-529) returns void.
                SceneCall::ViewerEffect(_) => Ok(SceneReply::Applied),
            };
            result.into()
        }));
        let addr = server.local_addr().unwrap();
        let speaker = expect_agent();
        let listener = CircuitExpect {
            agent_id: Uuid::from_u128(3),
            session_id: Uuid::from_u128(4),
            generation: Uuid::nil(),
            circuit_code: 43,
            region_id: speaker.region_id,
        };
        server.attach_chat(
            speaker.agent_id,
            "Test User".to_string(),
            [128.0, 128.0, 23.0],
            Uuid::nil(),
        );
        server.attach_chat(
            listener.agent_id,
            "Chat Bot".to_string(),
            [130.0, 128.0, 23.0],
            Uuid::nil(),
        );
        let speaker_server = server.clone();
        let listener_server = server.clone();
        let speaker_task = tokio::spawn(async move {
            speaker_server
                .serve_one(speaker, Duration::from_secs(20))
                .await
        });
        let listener_task = tokio::spawn(async move {
            listener_server
                .serve_one(listener, Duration::from_secs(20))
                .await
        });
        let left = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let right = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&left, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&left, &mut buf, RegionHandshake::ID).await);
        let mut said = ChatFromViewer::default();
        said.agent_data.agent_id = speaker.agent_id;
        said.agent_data.session_id = speaker.session_id;
        said.chat_data.message = str_field("before connect");
        said.chat_data.type_ = 1;
        said.chat_data.channel = 0;
        send(&left, addr, 2, &said, true).await;
        // The echo establishes that publication finished while the second
        // login had a pose but had not sent UseCircuitCode.
        let echo = wait_for_chat(&left, addr, &mut buf).await;
        assert_eq!(
            echo.decode::<ChatFromSimulator>()
                .unwrap()
                .chat_data
                .message,
            b"before connect\0"
        );
        send(&right, addr, 1, &use_circuit(3, 4, 43), true).await;
        assert!(wait_for(&right, &mut buf, RegionHandshake::ID).await);
        for (seq, channel, text, expected_type) in
            [(3, 0, "ferroan harness chat", 1), (4, i32::MAX, "debug", 6)]
        {
            said.chat_data.channel = channel;
            said.chat_data.message = str_field(text);
            send(&left, addr, seq, &said, true).await;
            for viewer in [&left, &right] {
                let packet = wait_for_chat(viewer, addr, &mut buf).await;
                assert!(packet.reliable());
                assert_eq!(packet.flags & PacketFlags::ZEROCODED, 0);
                let decoded = packet.decode::<ChatFromSimulator>().unwrap();
                assert_eq!(field_str(&decoded.chat_data.from_name), "Test User");
                assert_eq!(decoded.chat_data.source_id, speaker.agent_id);
                assert_eq!(decoded.chat_data.owner_id, speaker.agent_id);
                assert_eq!(decoded.chat_data.source_type, 1);
                assert_eq!(decoded.chat_data.chat_type, expected_type);
                assert_eq!(decoded.chat_data.audible, 1);
                assert_eq!(decoded.chat_data.message, str_field(text));
                assert_eq!(decoded.chat_data.position.to_array(), [128.0, 128.0, 23.0]);
            }
        }
        let mut request = LogoutRequest::default();
        request.agent_data.agent_id = speaker.agent_id;
        request.agent_data.session_id = speaker.session_id;
        send(&left, addr, 5, &request, true).await;
        request.agent_data.agent_id = listener.agent_id;
        request.agent_data.session_id = listener.session_id;
        send(&right, addr, 2, &request, true).await;
        assert!(wait_for(&left, &mut buf, LogoutReply::ID).await);
        assert!(wait_for(&right, &mut buf, LogoutReply::ID).await);
        speaker_task.await.unwrap().unwrap();
        listener_task.await.unwrap().unwrap();
    }

    fn name_request_packet(id: Uuid) -> ferroan_protocol::IncomingPacket {
        use ferroan_protocol::msgs::{UUIDNameRequest, uuid_name_request};
        let mut request = UUIDNameRequest::default();
        request
            .uuid_name_block
            .push(uuid_name_request::UUIDNameBlock { id });
        let mut bytes = Vec::new();
        build_packet(&request, 1, true, false, &[], &mut bytes).unwrap();
        parse_packet(&bytes).unwrap()
    }

    fn named_state(id: Uuid) -> super::State {
        let region =
            crate::names::RegionNames::start(Arc::new(crate::names::tests::Fake::default()));
        region.cache_found(id, crate::names::UserName::new("Chat", "Bot"));
        let mut state = super::State::new(
            crate::HandshakeConfig::for_region(Uuid::nil()),
            crate::ArrivalConfig::default(),
        );
        state.names = Some(region.circuit().0);
        state
    }

    /// A cached name is answered on the task outbox, until it holds
    /// `MAX_NAME_REPLIES` packets.
    #[tokio::test]
    async fn a_name_reply_waits_on_the_task_outbox_up_to_its_bound() {
        let id = Uuid::from_u128(0x79);
        let mut state = named_state(id);
        state.request_names(&name_request_packet(id)).unwrap();
        assert_eq!(state.pending_task.len(), 1);
        while state.pending_task.len() < super::MAX_NAME_REPLIES {
            let payload = state.pending_task[0].clone();
            state.pending_task.push_back(payload);
        }
        state.request_names(&name_request_packet(id)).unwrap();
        assert_eq!(state.pending_task.len(), super::MAX_NAME_REPLIES);
    }

    /// `HandleUUIDNameRequest` ignores a presence in transit.
    #[tokio::test]
    async fn a_name_request_in_transit_is_ignored() {
        let id = Uuid::from_u128(0x7a);
        let mut state = named_state(id);
        state.in_transit = true;
        state.request_names(&name_request_packet(id)).unwrap();
        assert!(state.pending_task.is_empty());
    }

    /// `UUIDNameRequest` with a known and an unknown id: one reliable,
    /// plain `UUIDNameReply` for the known one, none for the other.
    #[tokio::test]
    async fn a_name_request_answers_the_known_id_only() {
        use ferroan_protocol::msgs::{UUIDNameReply, UUIDNameRequest, uuid_name_request};
        let server = CircuitServer::bind().await.unwrap();
        let known = Uuid::from_u128(0x77);
        let unknown = Uuid::from_u128(0x78);
        server.enable_names(Arc::new(crate::names::tests::Fake::with_account(
            known, "Chat", "Bot",
        )));
        let addr = server.local_addr().unwrap();
        let agent = expect_agent();
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(agent, Duration::from_secs(20)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&sock, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&sock, &mut buf, RegionHandshake::ID).await);
        let mut request = UUIDNameRequest::default();
        for id in [unknown, known] {
            request
                .uuid_name_block
                .push(uuid_name_request::UUIDNameBlock { id });
        }
        send(&sock, addr, 2, &request, true).await;
        let mut replies = Vec::new();
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(1) {
            if let Some(packet) = recv(&sock, &mut buf, Duration::from_millis(100)).await
                && packet.id == UUIDNameReply::ID
            {
                assert!(packet.reliable());
                assert_eq!(packet.flags & PacketFlags::ZEROCODED, 0);
                replies.push(packet.decode::<UUIDNameReply>().unwrap());
            }
        }
        assert_eq!(replies.len(), 1, "{replies:?}");
        let block = &replies[0].uuid_name_block;
        assert_eq!(block.len(), 1);
        assert_eq!(block[0].id, known);
        assert_eq!(block[0].first_name, b"Chat\0");
        assert_eq!(block[0].last_name, b"Bot\0");
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent.agent_id;
        logout.agent_data.session_id = agent.session_id;
        send(&sock, addr, 3, &logout, true).await;
        assert!(wait_for(&sock, &mut buf, LogoutReply::ID).await);
        task.await.unwrap().unwrap();
    }

    /// `AgentDataUpdateRequest` (386) answers with one reliable, zero-coded
    /// `AgentDataUpdate` (387) carrying the scene's active group, when the
    /// scene has the groups module registered.
    #[tokio::test]
    async fn an_agent_data_update_request_is_answered_from_the_scene() {
        use ferroan_protocol::msgs::{AgentDataUpdate, AgentDataUpdateRequest};
        let server = CircuitServer::bind().await.unwrap();
        server.set_login_scene(Arc::new(|_agent, call| {
            let result: crate::circuit::SceneResult = match call {
                SceneCall::AgentDataUpdateRequest => {
                    Ok(SceneReply::AgentDataUpdate(super::SceneAgentData {
                        first_name: "Chat".to_string(),
                        last_name: "Bot".to_string(),
                        group_title: "Member".to_string(),
                        group_name: "East".to_string(),
                        active_group_id: Uuid::from_u128(0x0a),
                        group_powers: 33554440,
                    }))
                }
                _ => Ok(SceneReply::Missing),
            };
            result.into()
        }));
        let addr = server.local_addr().unwrap();
        let agent = expect_agent();
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(agent, Duration::from_secs(20)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&sock, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&sock, &mut buf, RegionHandshake::ID).await);
        let mut request = AgentDataUpdateRequest::default();
        request.agent_data.agent_id = agent.agent_id;
        request.agent_data.session_id = agent.session_id;
        send(&sock, addr, 2, &request, true).await;
        let mut replies = Vec::new();
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(1) {
            if let Some(packet) = recv(&sock, &mut buf, Duration::from_millis(100)).await
                && packet.id == AgentDataUpdate::ID
            {
                assert!(packet.reliable());
                assert_ne!(packet.flags & PacketFlags::ZEROCODED, 0);
                replies.push(packet.decode::<AgentDataUpdate>().unwrap());
            }
        }
        assert_eq!(replies.len(), 1, "{replies:?}");
        let data = &replies[0].agent_data;
        assert_eq!(data.agent_id, agent.agent_id);
        assert_eq!(data.first_name, b"Chat\0");
        assert_eq!(data.last_name, b"Bot\0");
        assert_eq!(data.group_title, b"Member\0");
        assert_eq!(data.group_name, b"East\0");
        assert_eq!(data.active_group_id, Uuid::from_u128(0x0a));
        assert_eq!(data.group_powers, 33554440);
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent.agent_id;
        logout.agent_data.session_id = agent.session_id;
        send(&sock, addr, 3, &logout, true).await;
        assert!(wait_for(&sock, &mut buf, LogoutReply::ID).await);
        task.await.unwrap().unwrap();
    }

    /// Q451's review FIX B: the 387 the circuit queues carries the group the
    /// scene named for the agent, and the circuit posts **that same group to
    /// the frame beside it** — for the agent the packet names, once per 387.
    /// The pin writes `ActiveGroupId` on the client view inside
    /// `SendAgentDataUpdate` (`LLClientView.cs` 3165-3168), the one door every
    /// agent-data update goes through, and this is the one place in the crate
    /// that builds an `AgentDataUpdate`, so the post lands where the pin's
    /// write does. The frame holds it because `GiveToTempWearer` reads the
    /// recipient's active group off its controlling client
    /// (`LSLSystemAPI.cs` 3981) and `SceneObjectGroup.SetOwner` writes it to
    /// every part (3928): without the post a flags-0 deed to a viewer would
    /// carry the zero group.
    #[tokio::test]
    async fn the_387_posts_the_group_it_names_to_the_frame() {
        use ferroan_protocol::msgs::{AgentDataUpdate, AgentDataUpdateRequest};
        let group = Uuid::from_u128(0x451b);
        let posted: Arc<Mutex<Vec<(Uuid, Uuid)>>> = Arc::new(Mutex::new(Vec::new()));
        let recorder = Arc::clone(&posted);
        let server = CircuitServer::bind().await.unwrap();
        server.set_login_scene(Arc::new(move |_agent, call| {
            if let SceneCall::ActiveGroup(named) = call {
                recorder.lock().unwrap().push((_agent, named));
            }
            let result: crate::circuit::SceneResult = match call {
                SceneCall::AgentDataUpdateRequest => {
                    Ok(SceneReply::AgentDataUpdate(super::SceneAgentData {
                        first_name: "Chat".to_string(),
                        last_name: "Bot".to_string(),
                        group_title: "Member".to_string(),
                        group_name: "East".to_string(),
                        active_group_id: group,
                        group_powers: 33554440,
                    }))
                }
                _ => Ok(SceneReply::Missing),
            };
            result.into()
        }));
        let addr = server.local_addr().unwrap();
        let agent = expect_agent();
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(agent, Duration::from_secs(20)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&sock, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&sock, &mut buf, RegionHandshake::ID).await);
        let mut request = AgentDataUpdateRequest::default();
        request.agent_data.agent_id = agent.agent_id;
        request.agent_data.session_id = agent.session_id;
        send(&sock, addr, 2, &request, true).await;
        let mut replies = Vec::new();
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(1) {
            if let Some(packet) = recv(&sock, &mut buf, Duration::from_millis(100)).await
                && packet.id == AgentDataUpdate::ID
            {
                replies.push(packet.decode::<AgentDataUpdate>().unwrap());
            }
        }
        assert_eq!(replies.len(), 1, "{replies:?}");
        assert_eq!(
            replies[0].agent_data.active_group_id, group,
            "the 387 did not carry the group the scene named"
        );
        // The post rides the same serve loop as the packet, so it is read after
        // the datagram the test waited for and not before it.
        let posted = posted.lock().unwrap().clone();
        assert_eq!(
            posted,
            vec![(agent.agent_id, group)],
            "the circuit posted {} for the group it named in the 387, where the pin writes `ActiveGroupId` on the client view for the agent the update is for (3164-3168) and one 387 went out",
            posted.len(),
        );
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent.agent_id;
        logout.agent_data.session_id = agent.session_id;
        send(&sock, addr, 3, &logout, true).await;
        assert!(wait_for(&sock, &mut buf, LogoutReply::ID).await);
        task.await.unwrap().unwrap();
    }

    /// The shipped configuration leaves the groups module unregistered: the
    /// scene answers [`SceneReply::Missing`] and the circuit sends nothing
    /// for 386.
    #[tokio::test]
    async fn an_agent_data_update_request_without_the_module_is_unanswered() {
        use ferroan_protocol::msgs::{AgentDataUpdate, AgentDataUpdateRequest};
        let server = CircuitServer::bind().await.unwrap();
        server.set_login_scene(Arc::new(|_agent, _call| {
            let result: crate::circuit::SceneResult = Ok(SceneReply::Missing);
            result.into()
        }));
        let addr = server.local_addr().unwrap();
        let agent = expect_agent();
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(agent, Duration::from_secs(20)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&sock, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&sock, &mut buf, RegionHandshake::ID).await);
        let mut request = AgentDataUpdateRequest::default();
        request.agent_data.agent_id = agent.agent_id;
        request.agent_data.session_id = agent.session_id;
        send(&sock, addr, 2, &request, true).await;
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(600) {
            let Some(packet) = recv(&sock, &mut buf, Duration::from_millis(100)).await else {
                continue;
            };
            assert_ne!(packet.id, AgentDataUpdate::ID, "387 leaked without a scene");
        }
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent.agent_id;
        logout.agent_data.session_id = agent.session_id;
        send(&sock, addr, 3, &logout, true).await;
        assert!(wait_for(&sock, &mut buf, LogoutReply::ID).await);
        task.await.unwrap().unwrap();
    }

    /// Every packet the circuit sent during `window`, mapped by `take` and kept
    /// in arrival order. `take` answers `None` for a packet the test is not
    /// counting, so one drain watches several ids at once; the window's own
    /// cost is the `recv` budget, not a sleep the test pays up front.
    ///
    /// A resend is not counted. The viewers these tests drive never ack, so a
    /// reliable reply stays in the circuit's unacked window and comes back every
    /// [`RESEND_AFTER`]; over a one-second drain that is a second copy of the
    /// same packet with the same sequence, which reads as a second reply and
    /// fails an `is_empty` or an exact count for a reason that has nothing to do
    /// with what the test is about. The test that is *about* the resend reads
    /// `IncomingPacket::resent` in its own loop
    /// (`an_unacked_handshake_is_resent_and_not_sent_twice`).
    async fn drain<T>(
        sock: &UdpSocket,
        buf: &mut [u8],
        window: Duration,
        mut take: impl FnMut(ferroan_protocol::IncomingPacket) -> Option<T>,
    ) -> Vec<T> {
        let mut found = Vec::new();
        let start = Instant::now();
        while start.elapsed() < window {
            let Some(packet) = recv(sock, buf, Duration::from_millis(100)).await else {
                continue;
            };
            if packet.resent() {
                continue;
            }
            if let Some(value) = take(packet) {
                found.push(value);
            }
        }
        found
    }

    /// What one packet the circuit sent means to a witness about silence: the
    /// circuit's own traffic, which it sends on its own schedule whatever the
    /// scene answers, or an application reply, which is a packet a viewer acts
    /// on and one the pin's five finance and vote handlers never send.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Seen {
        /// An ack of a packet the viewer sent (`flush_acks`), the circuit's ping
        /// (`send_ping`, every `PING_INTERVAL`) or the handshake the circuit
        /// sends for a viewer's circuit code (`handle`'s circuit-code branch, and
        /// `retarget_child` for a child that re-opens it). The pin sends all
        /// three on the same schedules, and none of them answers a request.
        Housekeeping(ferroan_protocol::MsgId),
        /// Every other packet, the (354), (356), (358), (360) and (362) beside
        /// them: a reply the viewer would act on.
        Application(ferroan_protocol::MsgId),
    }

    /// The three ids the circuit sends without being asked, and everything else
    /// an application reply.
    ///
    /// A silence window classifies with this rather than counting the ids it
    /// expects, because counting only the expected replies is blind to every
    /// other one: a handler that began answering the (353) with the (314) a
    /// money module sends for a balance request (`SendMoneyBalance`,
    /// `LLClientView.cs` 2320-2338, recorded at `fixtures/money/config.txt:320`)
    /// would still pass a test that counts 354, 356, 358, 360 and 362 alone. The
    /// pin's own answer to all five requests is silence
    /// (`fixtures/money/config.txt:391-395`), so the window rejects anything the
    /// circuit sends that is not its own acks, pings and handshake.
    fn classify(id: ferroan_protocol::MsgId) -> Seen {
        if matches!(id, PacketAck::ID | StartPingCheck::ID | RegionHandshake::ID) {
            Seen::Housekeeping(id)
        } else {
            Seen::Application(id)
        }
    }

    /// The two packets one activate answers with, so a single drain can watch
    /// both and the test can read their order out of the recorded calls. The
    /// header facts ride along because `ferroan_protocol::IncomingPacket::decode`
    /// hands back the body and not the header the circuit wrote.
    enum Answer {
        Data {
            reliable: bool,
            zerocoded: bool,
            message: ferroan_protocol::msgs::AgentDataUpdate,
        },
        Rows {
            reliable: bool,
            message: ferroan_protocol::msgs::AgentGroupDataUpdate,
        },
    }

    /// One activate's whole answer: the 387, the title the circuit posts to the
    /// frame between the two packets, and the 389.
    ///
    /// `GroupsModule.SendAgentGroupDataUpdate(remoteClient, true)`
    /// (1537-1556) runs `SendDataUpdate` — the 387 at 1640-1642 and, inside it
    /// at 1644-1645, `SendScenePresenceUpdate`, the store and the broadcast —
    /// and then the membership rows at 1552-1555. The order the test reads off
    /// the recorded calls is the order the pin runs them in: the activate is
    /// answered first, and the title post is made while the two packets go out
    /// around it.
    #[tokio::test]
    async fn an_activate_group_is_answered_with_the_387_the_title_post_and_the_389() {
        use ferroan_protocol::msgs::{ActivateGroup, AgentDataUpdate, AgentGroupDataUpdate};
        let east = Uuid::from_u128(0x0a);
        let server = CircuitServer::bind().await.unwrap();
        let calls: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&calls);
        server.set_login_scene(Arc::new(move |_agent, call| {
            let result: crate::circuit::SceneResult = match call {
                SceneCall::ActivateGroup(group) => {
                    recorded.lock().unwrap().push(format!("activate:{group}"));
                    Ok(SceneReply::GroupUpdate(super::SceneGroupUpdate {
                        agent_data: super::SceneAgentData {
                            first_name: "Chat".to_string(),
                            last_name: "Bot".to_string(),
                            group_title: "Member".to_string(),
                            group_name: "East".to_string(),
                            active_group_id: east,
                            group_powers: 33554440,
                        },
                        title: "Member".to_string(),
                        memberships: vec![super::SceneGroupMembership {
                            group_id: east,
                            group_name: "East".to_string(),
                            group_powers: 33554440,
                            accept_notices: true,
                            group_insignia_id: Uuid::from_u128(0xbb),
                            contribution: 7,
                            list_in_profile: true,
                            group_title: "Member".to_string(),
                        }],
                    }))
                }
                // The post the circuit makes between the two sends, where the
                // pin runs `SendScenePresenceUpdate` (1644-1645).
                SceneCall::GroupTitle(title) => {
                    recorded.lock().unwrap().push(format!("title:{title}"));
                    Ok(SceneReply::Applied)
                }
                _ => Ok(SceneReply::Missing),
            };
            result.into()
        }));
        let addr = server.local_addr().unwrap();
        let agent = expect_agent();
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(agent, Duration::from_secs(20)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&sock, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&sock, &mut buf, RegionHandshake::ID).await);
        let mut request = ActivateGroup::default();
        request.agent_data.agent_id = agent.agent_id;
        request.agent_data.session_id = agent.session_id;
        request.agent_data.group_id = east;
        send(&sock, addr, 2, &request, true).await;
        let sent = drain(&sock, &mut buf, Duration::from_secs(1), |packet| {
            if packet.id == AgentDataUpdate::ID {
                return Some(Answer::Data {
                    reliable: packet.reliable(),
                    zerocoded: packet.flags & PacketFlags::ZEROCODED != 0,
                    message: packet.decode::<AgentDataUpdate>().unwrap(),
                });
            }
            if packet.id == AgentGroupDataUpdate::ID {
                return Some(Answer::Rows {
                    reliable: packet.reliable(),
                    message: packet.decode::<AgentGroupDataUpdate>().unwrap(),
                });
            }
            None
        })
        .await;
        assert_eq!(
            calls.lock().unwrap().as_slice(),
            [format!("activate:{east}"), "title:Member".to_owned()],
            "the activate is answered, then the title is posted between the two sends"
        );
        let mut seen_update = None;
        let mut seen_rows = None;
        for packet in sent {
            match packet {
                Answer::Data {
                    reliable,
                    zerocoded,
                    message,
                } => seen_update = Some((reliable, zerocoded, message)),
                Answer::Rows { reliable, message } => seen_rows = Some((reliable, message)),
            }
        }
        let (reliable, zerocoded, update) = seen_update.expect("the 387 went out");
        assert!(reliable);
        assert!(zerocoded);
        let data = &update.agent_data;
        assert_eq!(data.agent_id, agent.agent_id);
        assert_eq!(data.first_name, b"Chat\0");
        assert_eq!(data.last_name, b"Bot\0");
        assert_eq!(data.group_title, b"Member\0");
        assert_eq!(data.group_name, b"East\0");
        assert_eq!(data.active_group_id, east);
        assert_eq!(data.group_powers, 33554440);
        let (reliable, rows) = seen_rows.expect("the 389 went out");
        assert!(reliable);
        assert_eq!(rows.agent_data.agent_id, agent.agent_id);
        assert_eq!(rows.group_data.len(), 1);
        let row = &rows.group_data[0];
        assert_eq!(row.group_id, east);
        assert_eq!(row.group_name, b"East\0");
        assert_eq!(row.group_powers, 33554440);
        assert!(row.accept_notices);
        assert_eq!(row.group_insignia_id, Uuid::from_u128(0xbb));
        assert_eq!(row.contribution, 7);
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent.agent_id;
        logout.agent_data.session_id = agent.session_id;
        send(&sock, addr, 3, &logout, true).await;
        assert!(wait_for(&sock, &mut buf, LogoutReply::ID).await);
        task.await.unwrap().unwrap();
    }

    /// FIX 1's route through the whole circuit. The region installs a caps
    /// registry and the viewer's seed has been fetched, so the registry holds
    /// their queue and the scene's `IEventQueue` is not null:
    /// `LLClientView.SendAgentGroupDataUpdate` (4221-4225) hands the rows to
    /// `EventQueueGetHandlers.GroupMembershipData` (4224) and no 389 goes out —
    /// the pin's `else` (4228-4246) never runs. The activate is still answered
    /// with its 387, which is not one of the membership rows.
    ///
    /// The bytes the queued event carries belong to `circuit_groups`' recorded
    /// case, which reads them off `tools/group-event-oracle`; this test reads
    /// the routing and asserts only what packet 389 has no room for, the
    /// `NewGroupData` list.
    #[tokio::test]
    async fn an_open_viewer_queue_takes_the_membership_rows_as_the_event() {
        use ferroan_protocol::msgs::{ActivateGroup, AgentDataUpdate, AgentGroupDataUpdate};
        let east = Uuid::from_u128(0x0a);
        let server = CircuitServer::bind().await.unwrap();
        let agent = expect_agent();
        let caps = crate::caps::CapsRegistry::new("http://127.0.0.1:9").unwrap();
        caps.register_agent(&format!("/CAPS/{}0000/", agent.agent_id), agent.agent_id)
            .unwrap();
        server.set_caps_registry(caps.clone());
        server.set_login_scene(Arc::new(move |_agent, call| {
            let result: crate::circuit::SceneResult = match call {
                SceneCall::ActivateGroup(_) => {
                    Ok(SceneReply::GroupUpdate(super::SceneGroupUpdate {
                        agent_data: super::SceneAgentData {
                            first_name: "Chat".to_string(),
                            last_name: "Bot".to_string(),
                            group_title: "Member".to_string(),
                            group_name: "East".to_string(),
                            active_group_id: east,
                            group_powers: 33554440,
                        },
                        title: "Member".to_string(),
                        memberships: vec![super::SceneGroupMembership {
                            group_id: east,
                            group_name: "East".to_string(),
                            group_powers: 33554440,
                            accept_notices: true,
                            group_insignia_id: Uuid::nil(),
                            contribution: 0,
                            list_in_profile: true,
                            group_title: "Member".to_string(),
                        }],
                    }))
                }
                SceneCall::GroupTitle(_) => Ok(SceneReply::Applied),
                _ => Ok(SceneReply::Missing),
            };
            result.into()
        }));
        let addr = server.local_addr().unwrap();
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(agent, Duration::from_secs(20)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&sock, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&sock, &mut buf, RegionHandshake::ID).await);
        let mut request = ActivateGroup::default();
        request.agent_data.agent_id = agent.agent_id;
        request.agent_data.session_id = agent.session_id;
        request.agent_data.group_id = east;
        send(&sock, addr, 2, &request, true).await;
        let sent = drain(&sock, &mut buf, Duration::from_secs(1), |packet| {
            (packet.id == AgentGroupDataUpdate::ID || packet.id == AgentDataUpdate::ID)
                .then_some(packet.id)
        })
        .await;
        assert!(
            !sent.contains(&AgentGroupDataUpdate::ID),
            "the 389 went out beside the event, which the pin's `else` (4228-4246) never runs"
        );
        assert!(
            sent.contains(&AgentDataUpdate::ID),
            "the activate's own 387 did not go out"
        );
        let queued = caps.queued_events(agent.agent_id).unwrap();
        assert_eq!(
            queued.len(),
            1,
            "the membership event did not reach the viewer's queue"
        );
        let event = String::from_utf8(queued[0].clone())
            .expect("the queued element is the handler's UTF-8 XML");
        assert!(
            event.contains("<key>message</key><string>AgentGroupDataUpdate</string>"),
            "the queued element is not the membership event: {event}"
        );
        assert!(
            event.contains(
                "<key>NewGroupData</key><array><map><key>ListInProfile</key>\
                 <boolean>1</boolean></map></array>"
            ),
            "the event carries no ListInProfile, the field packet 389 has no room for: {event}"
        );
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent.agent_id;
        logout.agent_data.session_id = agent.session_id;
        send(&sock, addr, 3, &logout, true).await;
        assert!(wait_for(&sock, &mut buf, LogoutReply::ID).await);
        task.await.unwrap().unwrap();
    }

    /// `UUIDGroupNameRequest` (237) answers with one 238 per group, in the
    /// packet's own order, each carrying the id it asked for and the name the
    /// region read. `GroupsModule.HandleUUIDGroupNameRequest` (323-340) fires
    /// one lookup per block and `SendGroupNameReply` (3595-3610) sends one
    /// packet per id, so a request for two groups gets two packets and not one
    /// carrying two blocks; a group with no row answers `Unknown`, which is the
    /// name the local connector's empty record gives.
    #[tokio::test]
    async fn a_uuid_group_name_request_is_answered_with_one_reply_per_group() {
        use ferroan_protocol::msgs::{
            UUIDGroupNameReply, UUIDGroupNameRequest, uuid_group_name_request,
        };
        let east = Uuid::from_u128(0x0a);
        let west = Uuid::from_u128(0x0b);
        let server = CircuitServer::bind().await.unwrap();
        server.set_login_scene(Arc::new(move |_agent, call| {
            let result: crate::circuit::SceneResult = match call {
                SceneCall::GroupNames(ids) => Ok(SceneReply::GroupNames(vec![
                    (ids[0], "East".to_string()),
                    (ids[1], "Unknown".to_string()),
                ])),
                _ => Ok(SceneReply::Missing),
            };
            result.into()
        }));
        let addr = server.local_addr().unwrap();
        let agent = expect_agent();
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(agent, Duration::from_secs(20)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&sock, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&sock, &mut buf, RegionHandshake::ID).await);
        let mut request = UUIDGroupNameRequest::default();
        request
            .uuid_name_block
            .push(uuid_group_name_request::UUIDNameBlock { id: east });
        request
            .uuid_name_block
            .push(uuid_group_name_request::UUIDNameBlock { id: west });
        send(&sock, addr, 2, &request, true).await;
        let replies = drain(&sock, &mut buf, Duration::from_secs(1), |packet| {
            (packet.id == UUIDGroupNameReply::ID)
                .then(|| packet.decode::<UUIDGroupNameReply>().unwrap())
        })
        .await;
        assert_eq!(replies.len(), 2, "one 238 per id the packet asked for");
        assert_eq!(replies[0].uuid_name_block.len(), 1);
        assert_eq!(replies[0].uuid_name_block[0].id, east);
        assert_eq!(replies[0].uuid_name_block[0].group_name, b"East\0");
        assert_eq!(replies[1].uuid_name_block.len(), 1);
        assert_eq!(replies[1].uuid_name_block[0].id, west);
        assert_eq!(replies[1].uuid_name_block[0].group_name, b"Unknown\0");
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent.agent_id;
        logout.agent_data.session_id = agent.session_id;
        send(&sock, addr, 3, &logout, true).await;
        assert!(wait_for(&sock, &mut buf, LogoutReply::ID).await);
        task.await.unwrap().unwrap();
    }

    /// Past `MAX_GROUP_NAMES` the whole request is refused and no 238 goes out
    /// for any of its ids, rather than the first sixty-four being answered and
    /// the rest dropped. The pin's handler walks the block list with no bound
    /// (`LLClientView.cs` 8967-8981); the bound is Ferroan's under AGENTS.md
    /// section 6 and `docs/limits/client.group-names.md` names it.
    #[tokio::test]
    async fn a_uuid_group_name_request_past_the_bound_is_refused_whole() {
        use ferroan_protocol::msgs::{
            UUIDGroupNameReply, UUIDGroupNameRequest, uuid_group_name_request,
        };
        let server = CircuitServer::bind().await.unwrap();
        let asked: Arc<Mutex<usize>> = Arc::new(Mutex::new(0));
        let counted = Arc::clone(&asked);
        server.set_login_scene(Arc::new(move |_agent, call| {
            let result: crate::circuit::SceneResult = match call {
                SceneCall::GroupNames(_) => {
                    *counted.lock().unwrap() += 1;
                    Ok(SceneReply::Missing)
                }
                _ => Ok(SceneReply::Missing),
            };
            result.into()
        }));
        let addr = server.local_addr().unwrap();
        let agent = expect_agent();
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(agent, Duration::from_secs(20)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&sock, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&sock, &mut buf, RegionHandshake::ID).await);
        let mut request = UUIDGroupNameRequest::default();
        for index in 0..=super::MAX_GROUP_NAMES {
            request
                .uuid_name_block
                .push(uuid_group_name_request::UUIDNameBlock {
                    id: Uuid::from_u128(index as u128),
                });
        }
        assert_eq!(request.uuid_name_block.len(), super::MAX_GROUP_NAMES + 1);
        send(&sock, addr, 2, &request, true).await;
        let replies = drain(&sock, &mut buf, Duration::from_secs(1), |packet| {
            (packet.id == UUIDGroupNameReply::ID)
                .then(|| packet.decode::<UUIDGroupNameReply>().unwrap())
        })
        .await;
        assert!(replies.is_empty(), "a refused request answers nothing");
        assert_eq!(
            *asked.lock().unwrap(),
            0,
            "the bound is read before the bridge is posted"
        );
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent.agent_id;
        logout.agent_data.session_id = agent.session_id;
        send(&sock, addr, 3, &logout, true).await;
        assert!(wait_for(&sock, &mut buf, LogoutReply::ID).await);
        task.await.unwrap().unwrap();
    }

    /// The five group finance and vote requests (353), (355), (357), (359)
    /// and (361) reach the scene and the wire stays silent. The pin's five
    /// handlers (`LLClientView.cs` 11815-11844) invoke events that no module
    /// subscribes at Pin10 `7dbaf74dd6` in any configuration — the
    /// declarations are `IClientAPI.cs` 1007-1015 and `LLClientView.cs`
    /// 269-277, and nothing in the tree joins one — and the five `Send*`
    /// methods that would answer them are dead (1496 and 1552 commented out
    /// "not in use and broken"; 1613, 1636 and 1669 with no caller). The
    /// money server that would subscribe is Q38b to Q38h; until then the
    /// region answers `SceneReply::Missing`, which posts nothing, so the
    /// (354), (356), (358), (360) and (362) the viewer would be waiting for
    /// never go out. The recorded verdict for the same silence over a real
    /// `LLClientView` is the money oracle's `group_finance` section in
    /// `fixtures/money/config.txt`.
    ///
    /// The window after the five requests classifies every packet it sees rather
    /// than counting the five replies, so a handler that answered one of them
    /// with any other packet fails the test on that packet's own id;
    /// `the_silence_window_classifies_the_three_housekeeping_ids` below pins the
    /// classifier itself.
    #[tokio::test]
    async fn the_five_group_finance_and_vote_requests_are_answered_with_silence() {
        use ferroan_protocol::msgs::{
            GroupAccountDetailsRequest, GroupAccountSummaryRequest,
            GroupAccountTransactionsRequest, GroupActiveProposalsRequest, GroupVoteHistoryRequest,
        };
        let server = CircuitServer::bind().await.unwrap();
        let calls: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&calls);
        server.set_login_scene(Arc::new(move |_agent, call| {
            let result: crate::circuit::SceneResult = match call {
                SceneCall::GroupAccountSummary(group) => {
                    recorded.lock().unwrap().push(format!("summary:{group}"));
                    Ok(SceneReply::Missing)
                }
                SceneCall::GroupAccountDetails { group, request_id } => {
                    recorded
                        .lock()
                        .unwrap()
                        .push(format!("details:{group}:{request_id}"));
                    Ok(SceneReply::Missing)
                }
                SceneCall::GroupAccountTransactions { group, request_id } => {
                    recorded
                        .lock()
                        .unwrap()
                        .push(format!("transactions:{group}:{request_id}"));
                    Ok(SceneReply::Missing)
                }
                SceneCall::GroupActiveProposals {
                    group,
                    transaction_id,
                } => {
                    recorded
                        .lock()
                        .unwrap()
                        .push(format!("proposals:{group}:{transaction_id}"));
                    Ok(SceneReply::Missing)
                }
                SceneCall::GroupVoteHistory {
                    group,
                    transaction_id,
                } => {
                    recorded
                        .lock()
                        .unwrap()
                        .push(format!("history:{group}:{transaction_id}"));
                    Ok(SceneReply::Missing)
                }
                _ => Ok(SceneReply::Missing),
            };
            result.into()
        }));
        let addr = server.local_addr().unwrap();
        let agent = expect_agent();
        let group = Uuid::from_u128(0x66);
        let request = Uuid::from_u128(0x77);
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(agent, Duration::from_secs(20)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&sock, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&sock, &mut buf, RegionHandshake::ID).await);

        let mut summary = GroupAccountSummaryRequest::default();
        summary.agent_data.agent_id = agent.agent_id;
        summary.agent_data.session_id = agent.session_id;
        summary.agent_data.group_id = group;
        summary.money_data.request_id = request;
        send(&sock, addr, 2, &summary, true).await;
        let mut details = GroupAccountDetailsRequest::default();
        details.agent_data.agent_id = agent.agent_id;
        details.agent_data.session_id = agent.session_id;
        details.agent_data.group_id = group;
        details.money_data.request_id = request;
        send(&sock, addr, 3, &details, true).await;
        let mut transactions = GroupAccountTransactionsRequest::default();
        transactions.agent_data.agent_id = agent.agent_id;
        transactions.agent_data.session_id = agent.session_id;
        transactions.agent_data.group_id = group;
        transactions.money_data.request_id = request;
        send(&sock, addr, 4, &transactions, true).await;
        let mut proposals = GroupActiveProposalsRequest::default();
        proposals.agent_data.agent_id = agent.agent_id;
        proposals.agent_data.session_id = agent.session_id;
        proposals.group_data.group_id = group;
        proposals.transaction_data.transaction_id = request;
        send(&sock, addr, 5, &proposals, true).await;
        let mut history = GroupVoteHistoryRequest::default();
        history.agent_data.agent_id = agent.agent_id;
        history.agent_data.session_id = agent.session_id;
        history.group_data.group_id = group;
        history.transaction_data.transaction_id = request;
        send(&sock, addr, 6, &history, true).await;

        // The drain classifies every packet the circuit sends in the second after
        // the five requests and keeps the application replies: one going out
        // fails the test on its own id, while the housekeeping the circuit sends
        // on its own schedule — an ack of one of the six reliable packets, a ping
        // on a five-second one, the handshake — is allowed, and printed with the
        // failure so a reader can see the window was not empty. Counting only
        // 354, 356, 358, 360 and 362 was blind to every other reply a handler
        // might have sent instead.
        let seen = drain(&sock, &mut buf, Duration::from_secs(1), |packet| {
            Some(classify(packet.id))
        })
        .await;
        let replies: Vec<ferroan_protocol::MsgId> = seen
            .iter()
            .filter_map(|packet| match packet {
                Seen::Application(id) => Some(*id),
                Seen::Housekeeping(_) => None,
            })
            .collect();
        assert!(
            replies.is_empty(),
            "an application reply went out for a request the pin leaves \
             unanswered: {replies:?} (the window saw {seen:?})"
        );
        assert_eq!(
            calls.lock().unwrap().clone(),
            vec![
                format!("summary:{group}"),
                format!("details:{group}:{request}"),
                format!("transactions:{group}:{request}"),
                format!("proposals:{group}:{request}"),
                format!("history:{group}:{request}"),
            ],
            "the five posts reached the scene, each with the packet's own ids"
        );

        // The circuit survives the five silent requests: the logout still
        // answers, which is what the pin does with a request whose handler
        // drops it on the floor. It also keeps the window's silence from reading
        // as a dead socket — the same circuit over the same UDP socket delivers
        // an application reply after the window closed.
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent.agent_id;
        logout.agent_data.session_id = agent.session_id;
        send(&sock, addr, 7, &logout, true).await;
        assert!(wait_for(&sock, &mut buf, LogoutReply::ID).await);
        task.await.unwrap().unwrap();
    }

    /// The classifier the silence window runs on, checked against ids the pin's
    /// own template carries and the money oracle records: the three the circuit
    /// sends on its own schedule are housekeeping, and an application reply is
    /// not — the five finance and vote replies the viewer would be waiting for
    /// (`fixtures/money/config.txt:371`, `:375`, `:379`, `:383` and `:387`), the
    /// (314) `SendMoneyBalance` answers a balance request with (`LLClientView.cs`
    /// 2320-2338, recorded at `fixtures/money/config.txt:320`), the (162) a pay
    /// price answers with (`:336`), the (238) a name bridge answers with and the
    /// logout reply.
    ///
    /// The window's witness needs this beside it: a classifier that called every
    /// id housekeeping would keep the five-request test green while rejecting
    /// nothing, which is the blindness the review found.
    #[test]
    fn the_silence_window_classifies_the_three_housekeeping_ids() {
        use ferroan_protocol::msgs::{
            GroupAccountDetailsReply, GroupAccountSummaryReply, GroupAccountTransactionsReply,
            GroupActiveProposalItemReply, GroupVoteHistoryItemReply, MoneyBalanceReply,
            PayPriceReply, UUIDGroupNameReply,
        };
        for id in [PacketAck::ID, StartPingCheck::ID, RegionHandshake::ID] {
            assert_eq!(
                classify(id),
                Seen::Housekeeping(id),
                "{id:?} is the circuit's own traffic, sent on its own schedule"
            );
        }
        for id in [
            GroupAccountSummaryReply::ID,
            GroupAccountDetailsReply::ID,
            GroupAccountTransactionsReply::ID,
            GroupActiveProposalItemReply::ID,
            GroupVoteHistoryItemReply::ID,
            MoneyBalanceReply::ID,
            UUIDGroupNameReply::ID,
            PayPriceReply::ID,
            LogoutReply::ID,
        ] {
            assert_eq!(
                classify(id),
                Seen::Application(id),
                "{id:?} is an application reply the pin's five handlers never send"
            );
        }
    }

    /// The drop counter for one limit id, read out of the metrics render: the
    /// readout `refuse_hits` above takes for `udp.derez-transactions`, for a
    /// bound that drops rather than refuses.
    fn bound_hits(limit: &str) -> u64 {
        hits(limit, "drop")
    }

    /// The counter for one limit id and action, read out of the same render:
    /// `ferroan_limit_hits_total{limit,action}` counts every report, so a bound
    /// that refuses, truncates, drops or delays is read the same way. Only a lower
    /// bound is assertable with it — the store is process-global and other tests
    /// on other threads report through it between the two reads.
    fn hits(limit: &str, action: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"{action}\"}} ");
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// The answer `GroupsModule.ActivateGroup` (788-799) gives for one group,
    /// the shape `an_activate_group_is_answered_with_the_387_the_title_post_and_the_389`
    /// builds inline: the active group's own data, its title, and its one
    /// membership row.
    fn activate_answer(group: Uuid) -> super::SceneGroupUpdate {
        super::SceneGroupUpdate {
            agent_data: super::SceneAgentData {
                first_name: "Chat".to_string(),
                last_name: "Bot".to_string(),
                group_title: "Member".to_string(),
                group_name: "East".to_string(),
                active_group_id: group,
                group_powers: 33554440,
            },
            title: "Member".to_string(),
            memberships: vec![super::SceneGroupMembership {
                group_id: group,
                group_name: "East".to_string(),
                group_powers: 33554440,
                accept_notices: true,
                group_insignia_id: Uuid::from_u128(0xbb),
                contribution: 7,
                list_in_profile: true,
                group_title: "Member".to_string(),
            }],
        }
    }

    /// The in-flight bound `docs/limits/client.group-requests.md` names: eight
    /// requests per circuit, and a ninth posted while all eight are admitted is
    /// refused before it reaches the queue, answers nothing, and reports the
    /// bound once.
    ///
    /// The bound is Ferroan's and not the pin's. `HandleActivateGroup`
    /// (`LLClientView.cs` 11806-11813) is a null-module test and one call, and
    /// 8680 registers the 368 async with no count behind it, so the pin runs as
    /// many of these as a client posts at once; AGENTS.md section 6 bounds them
    /// here instead, and `a_uuid_group_name_request_past_the_bound_is_refused_whole`
    /// above is the same readout for the 64-block bound beside it.
    ///
    /// Q759's first FIX changed what the eight are. They used to be eight tasks
    /// running together, so the scene was asked eight times over while the gate
    /// held; now one worker takes the requests in the order they came in and
    /// finishes each before the next, as the pin's single `m_asyncPacketProcess`
    /// worker does (`JobEngine.cs` 71, 75-81 and 246). The gate therefore holds
    /// the *first* request at the scene and the seven admitted behind it wait on
    /// the queue, and the count the bound reads is what that queue has admitted
    /// and not finished. Nine packets carry nine different group ids, and the
    /// 351 is not the request used here because its ten-second quiet window
    /// would suppress eight of the nine and the test would witness that bound
    /// instead of this one.
    #[tokio::test]
    async fn a_ninth_group_request_is_refused_while_eight_bridges_hold() {
        use ferroan_protocol::msgs::{ActivateGroup, AgentDataUpdate};
        let server = CircuitServer::bind().await.unwrap();
        let asked: Arc<Mutex<Vec<Uuid>>> = Arc::new(Mutex::new(Vec::new()));
        let counted = Arc::clone(&asked);
        // A gate and not an event: the test opens it after every request has
        // been posted, so a bridge that only reaches its await then still finds
        // the permits it is owed.
        let gate = Arc::new(tokio::sync::Semaphore::new(0));
        let held = Arc::clone(&gate);
        server.set_login_scene(Arc::new(move |_agent, call| {
            // The id is copied out of the call before the future takes it, so
            // nothing the answer holds borrows the call this closure was given.
            let group = match &call {
                SceneCall::ActivateGroup(group) => Some(*group),
                _ => None,
            };
            if let Some(group) = group {
                counted.lock().unwrap().push(group);
                let gate = Arc::clone(&held);
                return crate::circuit::SceneAnswer::wait(async move {
                    let _permit = gate.acquire().await;
                    Ok(SceneReply::GroupUpdate(activate_answer(group)))
                });
            }
            let result: crate::circuit::SceneResult = match call {
                // The title post the circuit makes between the two sends.
                SceneCall::GroupTitle(_) => Ok(SceneReply::Applied),
                _ => Ok(SceneReply::Missing),
            };
            result.into()
        }));
        let addr = server.local_addr().unwrap();
        let agent = expect_agent();
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(agent, Duration::from_secs(60)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&sock, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&sock, &mut buf, RegionHandshake::ID).await);

        // Read before the ninth request goes out, so the delta below is this
        // test's own refusal and not another test's.
        let refused_before = bound_hits(ferroan_diag::CLIENT_GROUP_REQUESTS);
        let groups: Vec<Uuid> = (0..=super::MAX_GROUP_REQUESTS)
            .map(|index| Uuid::from_u128(0x40 + u128::try_from(index).unwrap()))
            .collect();
        assert_eq!(groups.len(), super::MAX_GROUP_REQUESTS + 1);
        let ninth = groups[super::MAX_GROUP_REQUESTS];
        let mut seq = 2u32;
        for group in &groups {
            let mut request = ActivateGroup::default();
            request.agent_data.agent_id = agent.agent_id;
            request.agent_data.session_id = agent.session_id;
            request.agent_data.group_id = *group;
            send(&sock, addr, seq, &request, true).await;
            seq += 1;
        }

        // Wait for the count to stop moving rather than for it to reach eight:
        // a cap that did not hold would post its ninth bridge a moment later,
        // and stopping at eight would read that as the refusal it is not. Half
        // a second unmoved is the window.
        let mut last = usize::MAX;
        let mut still = 0;
        for _ in 0..120 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let now = asked.lock().unwrap().len();
            still = if now == last { still + 1 } else { 0 };
            last = now;
            if still >= 5 {
                break;
            }
        }
        let asked = asked.lock().unwrap().clone();
        // One worker and not eight tasks: the gate holds the first request at the
        // scene and the seven admitted behind it wait on the queue, so exactly one
        // group has been asked and it is the first one posted. A scene asked eight
        // times over here would be the old shape, and one asked in another order
        // would be a worker that does not keep it.
        assert_eq!(
            asked,
            [groups[0]],
            "the worker asked the first posted request and no other while the gate \
             held"
        );
        assert!(
            !asked.contains(&ninth),
            "the ninth request's own group never reaches the scene"
        );
        assert_eq!(
            bound_hits(ferroan_diag::CLIENT_GROUP_REQUESTS),
            refused_before + 1,
            "the refusal reports `client.group-requests` once"
        );

        // Open the gate. Eight permits for the eight admitted requests, which the
        // worker now takes one at a time in the order they were posted, and the
        // answer channel holds eight, so eight answers fit and the send arm's own
        // bound is not what fires here.
        for _ in 0..super::MAX_GROUP_REQUESTS {
            gate.add_permits(1);
        }
        let answered = drain(&sock, &mut buf, Duration::from_secs(2), |packet| {
            (packet.id == AgentDataUpdate::ID)
                .then(|| packet.decode::<AgentDataUpdate>().ok())
                .flatten()
                .map(|update| update.agent_data.active_group_id)
        })
        .await;
        assert_eq!(
            answered,
            groups[..super::MAX_GROUP_REQUESTS].to_vec(),
            "the eight admitted requests answer in the order they were posted and \
             the ninth sends nothing"
        );

        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent.agent_id;
        logout.agent_data.session_id = agent.session_id;
        send(&sock, addr, seq, &logout, true).await;
        assert!(wait_for(&sock, &mut buf, LogoutReply::ID).await);
        task.await.unwrap().unwrap();
    }

    /// Polls `condition` every 20 ms for `window` and returns whether it held.
    ///
    /// Every ordering witness below is a race against a task the test does not
    /// own, so each waits for the state it is about to assert rather than sleeping
    /// a fixed span. A sleep tuned to be quick is also quick enough to pass on the
    /// shape the test means to fail, and one tuned to be safe makes the suite slow
    /// for a state that arrives in under a millisecond.
    async fn waits_for(condition: impl Fn() -> bool + Send, window: Duration) -> bool {
        let start = Instant::now();
        while start.elapsed() < window {
            if condition() {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        condition()
    }

    /// How long a negative witness stays quiet before the test reads it as one.
    /// The shape these tests are red on answers inside a millisecond of the gate
    /// opening, so half a second excludes a task that was merely scheduled late
    /// and still costs less than the suite notices.
    const QUIET_WINDOW: Duration = Duration::from_millis(500);

    /// Q759 FIX 1's first named case: two writes with the first held open.
    ///
    /// `LLClientView.m_asyncPacketProcess` is one `JobEngine` whose concurrency is
    /// left at its default of 1 (`LLClientView.cs` 555, `JobEngine.cs` 71, 75-81)
    /// and whose worker runs one action to completion before it takes the next
    /// (`JobEngine.cs` 246); `HandleSetGroupAcceptNotices` (12105-12115) is
    /// registered on it at 8688. Two (370) packets therefore reach the region one
    /// at a time and in the order they were posted, so what the viewer has stored
    /// at the end is the second one written — `GroupsModule.SetGroupAcceptNotices`
    /// (960-966) storing through `UpdateMembership`.
    ///
    /// A task per request gets it the other way round: both writes reach the scene
    /// at once, the second finishes while the first is held, and the delayed first
    /// write then overwrites the viewer's newer choice. The gate holds the first
    /// open for exactly that reason, and the second is released before it so the
    /// wrong shape has its window to show itself.
    #[tokio::test]
    async fn two_accept_notices_writes_finish_in_the_order_they_came_in() {
        use ferroan_protocol::msgs::SetGroupAcceptNotices;
        let group = Uuid::from_u128(0x41);
        let server = CircuitServer::bind().await.unwrap();
        let asked: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&asked);
        let finished: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let done = Arc::clone(&finished);
        // What the viewer has stored: the pin's `UpdateMembership` row, and the
        // one thing a delayed write gets wrong.
        let stored: Arc<Mutex<Option<bool>>> = Arc::new(Mutex::new(None));
        let kept = Arc::clone(&stored);
        // One gate per write. The two packets carry the same group and differ in
        // nothing but the flag, so the flag is the only thing that can tell them
        // apart — and it is also the choice being stored.
        let gate_on = Arc::new(tokio::sync::Semaphore::new(0));
        let held_on = Arc::clone(&gate_on);
        let gate_off = Arc::new(tokio::sync::Semaphore::new(0));
        let held_off = Arc::clone(&gate_off);
        server.set_login_scene(Arc::new(move |_agent, call| {
            // The flag is copied out of the call before the future takes it, as
            // above, so nothing the answer holds borrows the call.
            let asked_for = match &call {
                SceneCall::SetGroupAcceptNotices {
                    group: posted,
                    accept_notices,
                    ..
                } if *posted == group => Some(*accept_notices),
                _ => None,
            };
            let Some(accept_notices) = asked_for else {
                let result: super::SceneResult = Ok(SceneReply::Missing);
                return result.into();
            };
            let label = if accept_notices { "on" } else { "off" };
            recorded.lock().unwrap().push(format!("write:{label}"));
            let gate = if accept_notices {
                Arc::clone(&held_on)
            } else {
                Arc::clone(&held_off)
            };
            let sink = Arc::clone(&done);
            let kept = Arc::clone(&kept);
            super::SceneAnswer::wait(async move {
                let _permit = gate.acquire().await;
                // The store runs at completion and not at the ask: this is where
                // the pin's worker reaches once the service call has returned.
                *kept.lock().unwrap() = Some(accept_notices);
                sink.lock().unwrap().push(format!("done:{label}"));
                Ok(SceneReply::Missing)
            })
        }));
        let addr = server.local_addr().unwrap();
        let agent = expect_agent();
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(agent, Duration::from_secs(60)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&sock, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&sock, &mut buf, RegionHandshake::ID).await);

        let mut seq = 2u32;
        for accept_notices in [true, false] {
            let mut request = SetGroupAcceptNotices::default();
            request.agent_data.agent_id = agent.agent_id;
            request.agent_data.session_id = agent.session_id;
            request.data.group_id = group;
            request.data.accept_notices = accept_notices;
            request.new_data.list_in_profile = true;
            send(&sock, addr, seq, &request, true).await;
            seq += 1;
        }

        // The first write is asked and held there; the second is on the queue
        // behind it.
        assert!(
            waits_for(|| !asked.lock().unwrap().is_empty(), Duration::from_secs(5)).await,
            "a write reached the scene"
        );
        assert_eq!(
            asked.lock().unwrap().as_slice(),
            ["write:on".to_owned()],
            "the write the scene holds is the one posted first"
        );

        // Release the second and give the wrong shape its window: a task per
        // request finishes it now and leaves the viewer holding "off" until the
        // first write lands on top of it.
        gate_off.add_permits(1);
        assert!(
            !waits_for(|| !finished.lock().unwrap().is_empty(), QUIET_WINDOW).await,
            "the second write waits on the queue while the first is held"
        );
        assert_eq!(
            *stored.lock().unwrap(),
            None,
            "nothing is stored while the first write is held"
        );

        gate_on.add_permits(1);
        assert!(
            waits_for(
                || finished.lock().unwrap().len() == 2,
                Duration::from_secs(5)
            )
            .await,
            "both writes finished"
        );
        assert_eq!(
            finished.lock().unwrap().as_slice(),
            ["done:on".to_owned(), "done:off".to_owned()],
            "the write that came first finishes first, as the pin's one worker does"
        );
        assert_eq!(
            asked.lock().unwrap().as_slice(),
            ["write:on".to_owned(), "write:off".to_owned()],
            "the scene is asked in the order the viewer posted"
        );
        assert_eq!(
            *stored.lock().unwrap(),
            Some(false),
            "the delayed first write leaves the viewer's last choice stored"
        );

        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent.agent_id;
        logout.agent_data.session_id = agent.session_id;
        send(&sock, addr, seq, &logout, true).await;
        assert!(wait_for(&sock, &mut buf, LogoutReply::ID).await);
        task.await.unwrap().unwrap();
    }

    /// Q759 FIX 1's second named case: a write and the read after it.
    ///
    /// One queue carries all seven group handlers (8680-8688), so a (368) activate
    /// posted behind a held (370) write is not asked until that write has finished,
    /// and the 387 its answer raises cannot overtake the write the viewer made
    /// first. `GroupsModule.ActivateGroup` (788-799) reads the membership through
    /// the same service the write goes to, so an activate that ran ahead of a held
    /// write would answer the viewer from state the write had not reached.
    #[tokio::test]
    async fn a_write_holds_the_read_that_follows_it() {
        use ferroan_protocol::msgs::{ActivateGroup, AgentDataUpdate, SetGroupAcceptNotices};
        let group = Uuid::from_u128(0x42);
        let server = CircuitServer::bind().await.unwrap();
        let asked: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&asked);
        let finished: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let done = Arc::clone(&finished);
        let scene_done = Arc::clone(&finished);
        let gate = Arc::new(tokio::sync::Semaphore::new(0));
        let held = Arc::clone(&gate);
        server.set_login_scene(Arc::new(move |_agent, call| {
            if matches!(call, SceneCall::SetGroupAcceptNotices { .. }) {
                recorded.lock().unwrap().push("write".to_owned());
                let gate = Arc::clone(&held);
                let sink = Arc::clone(&scene_done);
                return super::SceneAnswer::wait(async move {
                    let _permit = gate.acquire().await;
                    sink.lock().unwrap().push("done:write".to_owned());
                    Ok(SceneReply::Missing)
                });
            }
            let result: super::SceneResult = match call {
                SceneCall::ActivateGroup(read) => {
                    recorded.lock().unwrap().push(format!("read:{read}"));
                    Ok(SceneReply::GroupUpdate(activate_answer(read)))
                }
                // The title post the circuit makes between the two sends.
                SceneCall::GroupTitle(title) => {
                    recorded.lock().unwrap().push(format!("title:{title}"));
                    Ok(SceneReply::Applied)
                }
                _ => Ok(SceneReply::Missing),
            };
            result.into()
        }));
        let addr = server.local_addr().unwrap();
        let agent = expect_agent();
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(agent, Duration::from_secs(60)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&sock, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&sock, &mut buf, RegionHandshake::ID).await);

        let mut write = SetGroupAcceptNotices::default();
        write.agent_data.agent_id = agent.agent_id;
        write.agent_data.session_id = agent.session_id;
        write.data.group_id = group;
        write.data.accept_notices = false;
        write.new_data.list_in_profile = true;
        send(&sock, addr, 2, &write, true).await;
        let mut read = ActivateGroup::default();
        read.agent_data.agent_id = agent.agent_id;
        read.agent_data.session_id = agent.session_id;
        read.agent_data.group_id = group;
        send(&sock, addr, 3, &read, true).await;

        assert!(
            waits_for(|| !asked.lock().unwrap().is_empty(), Duration::from_secs(5)).await,
            "a write reached the scene"
        );
        assert!(
            !waits_for(|| asked.lock().unwrap().len() > 1, QUIET_WINDOW).await,
            "the read posted behind the write is not asked while the write is held"
        );

        gate.add_permits(1);
        assert!(
            waits_for(|| done.lock().unwrap().len() == 1, Duration::from_secs(5)).await,
            "the write finished once its gate opened"
        );
        let answered = drain(&sock, &mut buf, Duration::from_secs(1), |packet| {
            (packet.id == AgentDataUpdate::ID)
                .then(|| packet.decode::<AgentDataUpdate>().ok())
                .flatten()
                .map(|update| update.agent_data.active_group_id)
        })
        .await;
        assert_eq!(
            answered,
            [group],
            "the read's 387 goes out once the write in front of it is through"
        );
        assert_eq!(
            asked.lock().unwrap().as_slice(),
            [
                "write".to_owned(),
                format!("read:{group}"),
                "title:Member".to_owned(),
            ],
            "the write is asked first, then the read, and the title post the read raises"
        );

        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent.agent_id;
        logout.agent_data.session_id = agent.session_id;
        send(&sock, addr, 4, &logout, true).await;
        assert!(wait_for(&sock, &mut buf, LogoutReply::ID).await);
        task.await.unwrap().unwrap();
    }

    /// Q759 FIX 1's fourth named case: a circuit that goes away while one request
    /// is held, driven all the way through a logout.
    ///
    /// The worker ends with its circuit and the serve loop never waits on it
    /// ([`super::spawn_group_requests`]), so a logout with a write held open
    /// returns at once instead of behind the region's service call. What is left
    /// is the held call itself, and the review's open point is what becomes of
    /// it: the worker is the only holder of the future, so ending the worker
    /// cancels the call rather than waiting it out. The pin arrives at the same
    /// place from the other side — its stopped engine disposes the collection it
    /// still holds jobs on (`JobEngine.cs` 121-124) — and neither leaves a
    /// disconnected viewer's worker, its backlog, or a stalled service call behind.
    /// The request queued behind the held write is never asked and is released
    /// with the queue, and nothing group-shaped leaves a circuit that has gone.
    ///
    /// The witness is a drop and not a counter, for the reason the two
    /// `circuit_groups` tests give: "the write completed nothing" is also true of
    /// a worker that is merely stuck, which is the shape this FIX removes. The
    /// gate is opened afterwards anyway, and the write is then shown to have
    /// completed nothing still, because there is no worker left to run its rest.
    #[tokio::test]
    async fn a_circuit_that_goes_away_while_one_request_is_held_releases_it_and_asks_no_more() {
        use ferroan_protocol::msgs::{
            ActivateGroup, AgentDataUpdate, AgentGroupDataUpdate, SetGroupAcceptNotices,
        };
        let group = Uuid::from_u128(0x43);
        let server = CircuitServer::bind().await.unwrap();
        let asked: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&asked);
        let finished: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let done = Arc::clone(&finished);
        let scene_done = Arc::clone(&finished);
        let gate = Arc::new(tokio::sync::Semaphore::new(0));
        let held = Arc::clone(&gate);
        // What the FIX turns on, witnessed by a going-away rather than by a count:
        // a worker that is merely stuck also completes nothing, and that is the
        // shape this item removes. The guard is local because the one in
        // `circuit_groups`'s test module is private to it, and this crate has no
        // shared `#[cfg(test)]` support module to widen for a single struct.
        let cancelled = Arc::new(AtomicBool::new(false));
        struct Cancelled(Arc<AtomicBool>);
        impl Drop for Cancelled {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        let witness = Arc::clone(&cancelled);
        server.set_login_scene(Arc::new(move |_agent, call| {
            if matches!(call, SceneCall::SetGroupAcceptNotices { .. }) {
                recorded.lock().unwrap().push("write".to_owned());
                let gate = Arc::clone(&held);
                let sink = Arc::clone(&scene_done);
                let flag = Arc::clone(&witness);
                return super::SceneAnswer::wait(async move {
                    // The worker holds this future and nothing else does, so the
                    // circuit going ends the call with it.
                    let _cancelled = Cancelled(flag);
                    let _permit = gate.acquire().await;
                    sink.lock().unwrap().push("done:write".to_owned());
                    Ok(SceneReply::Missing)
                });
            }
            let result: super::SceneResult = match call {
                SceneCall::ActivateGroup(read) => {
                    recorded.lock().unwrap().push(format!("read:{read}"));
                    Ok(SceneReply::GroupUpdate(activate_answer(read)))
                }
                SceneCall::GroupTitle(title) => {
                    recorded.lock().unwrap().push(format!("title:{title}"));
                    Ok(SceneReply::Applied)
                }
                _ => Ok(SceneReply::Missing),
            };
            result.into()
        }));
        let addr = server.local_addr().unwrap();
        let agent = expect_agent();
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(agent, Duration::from_secs(60)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&sock, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&sock, &mut buf, RegionHandshake::ID).await);

        let mut write = SetGroupAcceptNotices::default();
        write.agent_data.agent_id = agent.agent_id;
        write.agent_data.session_id = agent.session_id;
        write.data.group_id = group;
        write.data.accept_notices = false;
        write.new_data.list_in_profile = true;
        send(&sock, addr, 2, &write, true).await;
        let mut read = ActivateGroup::default();
        read.agent_data.agent_id = agent.agent_id;
        read.agent_data.session_id = agent.session_id;
        read.agent_data.group_id = group;
        send(&sock, addr, 3, &read, true).await;
        assert!(
            waits_for(|| !asked.lock().unwrap().is_empty(), Duration::from_secs(5)).await,
            "a write reached the scene before the logout arrived"
        );

        // The logout answer does not wait on the held call, and neither does the
        // circuit's own end.
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent.agent_id;
        logout.agent_data.session_id = agent.session_id;
        send(&sock, addr, 4, &logout, true).await;
        assert!(wait_for(&sock, &mut buf, LogoutReply::ID).await);
        task.await.unwrap().unwrap();

        // Nothing group-shaped went out with the circuit, and the read queued
        // behind the held write was never asked.
        let left = drain(&sock, &mut buf, QUIET_WINDOW, |packet| {
            (packet.id == AgentDataUpdate::ID || packet.id == AgentGroupDataUpdate::ID)
                .then_some(())
        })
        .await;
        assert!(
            left.is_empty(),
            "a circuit that has gone sends no group packet: {left:?}"
        );
        assert_eq!(
            asked.lock().unwrap().as_slice(),
            ["write".to_owned()],
            "the read behind the held write is never asked of a circuit that has gone"
        );

        // The held call ends with its worker instead of being left pending on a
        // queue nobody will drain: a disconnected viewer's stalled service call
        // would otherwise retain the task and every request behind it. The pin
        // reaches the same end from the other side — its stopped engine disposes
        // the collection it still holds jobs on (`JobEngine.cs` 121-124) — and the
        // gate is opened here anyway, to show that nothing runs afterwards.
        assert!(
            waits_for(|| cancelled.load(Ordering::SeqCst), Duration::from_secs(5)).await,
            "the held call is cancelled when the circuit goes, its gate never opened"
        );
        assert!(
            done.lock().unwrap().is_empty(),
            "a call cancelled with its worker reaches no completion"
        );
        gate.add_permits(1);
        assert!(
            !waits_for(|| !done.lock().unwrap().is_empty(), QUIET_WINDOW).await,
            "opening the gate after the circuit went completes nothing: the worker is gone"
        );
        assert_eq!(
            asked.lock().unwrap().as_slice(),
            ["write".to_owned()],
            "ending the held call asks nothing further"
        );
    }

    /// `GroupTitlesRequest` (375) answers one 376 carrying every title, the
    /// packet's own `AgentID`, `GroupID` and `RequestID`, and each title cut
    /// through `Util.StringToBytes256` — `LLClientView.HandleGroupTitlesRequest`
    /// (11846-11876). The selected flag is the region's, read off the agent's
    /// own active role.
    #[tokio::test]
    async fn a_group_titles_request_reply_echoes_the_packets_own_ids() {
        use ferroan_protocol::msgs::{GroupTitlesReply, GroupTitlesRequest};
        let group = Uuid::from_u128(0x0a);
        let request_id = Uuid::from_u128(0x0c);
        let owner_role = Uuid::from_u128(0x0d);
        let server = CircuitServer::bind().await.unwrap();
        server.set_login_scene(Arc::new(move |_agent, call| {
            let result: crate::circuit::SceneResult = match call {
                SceneCall::GroupTitles(_) => Ok(SceneReply::GroupTitles(vec![
                    super::SceneGroupTitle {
                        title: "Everyone".to_string(),
                        role_id: Uuid::from_u128(0x0e),
                        selected: false,
                    },
                    super::SceneGroupTitle {
                        title: "Member".to_string(),
                        role_id: owner_role,
                        selected: true,
                    },
                ])),
                _ => Ok(SceneReply::Missing),
            };
            result.into()
        }));
        let addr = server.local_addr().unwrap();
        let agent = expect_agent();
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(agent, Duration::from_secs(20)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&sock, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&sock, &mut buf, RegionHandshake::ID).await);
        let mut request = GroupTitlesRequest::default();
        request.agent_data.agent_id = agent.agent_id;
        request.agent_data.session_id = agent.session_id;
        request.agent_data.group_id = group;
        request.agent_data.request_id = request_id;
        send(&sock, addr, 2, &request, true).await;
        let replies = drain(&sock, &mut buf, Duration::from_secs(1), |packet| {
            (packet.id == GroupTitlesReply::ID)
                .then(|| packet.decode::<GroupTitlesReply>().unwrap())
        })
        .await;
        assert_eq!(replies.len(), 1, "one 376 carrying every title");
        let reply = &replies[0];
        assert_eq!(reply.agent_data.agent_id, agent.agent_id);
        assert_eq!(reply.agent_data.group_id, group);
        assert_eq!(reply.agent_data.request_id, request_id);
        assert_eq!(reply.group_data.len(), 2);
        assert_eq!(reply.group_data[0].title, b"Everyone\0");
        assert_eq!(reply.group_data[0].role_id, Uuid::from_u128(0x0e));
        assert!(!reply.group_data[0].selected);
        assert_eq!(reply.group_data[1].title, b"Member\0");
        assert_eq!(reply.group_data[1].role_id, owner_role);
        assert!(reply.group_data[1].selected);
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent.agent_id;
        logout.agent_data.session_id = agent.session_id;
        send(&sock, addr, 3, &logout, true).await;
        assert!(wait_for(&sock, &mut buf, LogoutReply::ID).await);
        task.await.unwrap().unwrap();
    }

    /// `GroupNoticesListRequest` (58) answers one (59) carrying every row the
    /// scene returned, in the order it returned them, with the requester and the
    /// requested group echoed and each of the two strings cut through
    /// `Util.StringToBytes256` — `LLClientView.HandleGroupNoticesListRequest`
    /// (12135-12167). The order is the witness that nothing sorted or dropped a
    /// row: the pin's `foreach` at 12153 walks the array it was given, and
    /// `groups.notice-list-rows` has already ordered and bounded the read.
    #[tokio::test]
    async fn a_group_notices_list_request_answers_one_59_in_the_orders_rows() {
        use ferroan_protocol::msgs::{GroupNoticesListReply, GroupNoticesListRequest};
        let group = Uuid::from_u128(0x58);
        let server = CircuitServer::bind().await.unwrap();
        server.set_login_scene(Arc::new(move |_agent, call| {
            let result: crate::circuit::SceneResult = match call {
                SceneCall::GroupNoticesList(asked) if asked == group => {
                    Ok(SceneReply::GroupNotices(vec![
                        super::SceneGroupNotice {
                            notice_id: Uuid::from_u128(0xf1),
                            timestamp: 1_700_000_001,
                            from_name: "First Sender".to_string(),
                            subject: "First subject".to_string(),
                            has_attachment: true,
                            asset_type: 7,
                        },
                        super::SceneGroupNotice {
                            notice_id: Uuid::from_u128(0xf2),
                            timestamp: 1_700_000_000,
                            from_name: "Second Sender".to_string(),
                            subject: String::new(),
                            has_attachment: false,
                            asset_type: 0,
                        },
                    ]))
                }
                _ => Ok(SceneReply::Missing),
            };
            result.into()
        }));
        let addr = server.local_addr().unwrap();
        let agent = expect_agent();
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(agent, Duration::from_secs(20)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&sock, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&sock, &mut buf, RegionHandshake::ID).await);
        let mut request = GroupNoticesListRequest::default();
        request.agent_data.agent_id = agent.agent_id;
        request.agent_data.session_id = agent.session_id;
        request.data.group_id = group;
        send(&sock, addr, 2, &request, true).await;
        let replies = drain(&sock, &mut buf, Duration::from_secs(1), |packet| {
            (packet.id == GroupNoticesListReply::ID)
                .then(|| packet.decode::<GroupNoticesListReply>().unwrap())
        })
        .await;
        assert_eq!(replies.len(), 1, "one 59 per request, however many rows");
        let reply = &replies[0];
        assert_eq!(reply.agent_data.agent_id, agent.agent_id);
        assert_eq!(reply.agent_data.group_id, group, "the request's own group");
        assert_eq!(reply.data.len(), 2);
        assert_eq!(reply.data[0].notice_id, Uuid::from_u128(0xf1));
        assert_eq!(reply.data[0].timestamp, 1_700_000_001);
        assert_eq!(reply.data[0].from_name, b"First Sender\0");
        assert_eq!(reply.data[0].subject, b"First subject\0");
        assert!(reply.data[0].has_attachment);
        assert_eq!(reply.data[0].asset_type, 7);
        assert_eq!(reply.data[1].notice_id, Uuid::from_u128(0xf2));
        assert_eq!(reply.data[1].from_name, b"Second Sender\0");
        // An empty stored field answers the empty array and not one NUL: both
        // fields go through `Util.StringToBytes256` (`LLClientView.cs`
        // 12159-12160), which `Util.cs` 2880-2882 defines as the one-line
        // wrapper over the capped two-argument form, and
        // `fixtures/dialog-bytes/dialog-bytes.txt` records that form answering
        // `str24 empty in= out=-` — the cap at 24 rather than 255, because the
        // cap only decides a long input and an empty one is empty under any.
        assert_eq!(
            reply.data[1].subject, b"",
            "an empty subject is the empty array"
        );
        assert!(!reply.data[1].has_attachment);
        assert_eq!(reply.data[1].asset_type, 0);
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent.agent_id;
        logout.agent_data.session_id = agent.session_id;
        send(&sock, addr, 3, &logout, true).await;
        assert!(wait_for(&sock, &mut buf, LogoutReply::ID).await);
        task.await.unwrap().unwrap();
    }

    /// A stored field past the (59)'s wire allowance goes out cut and reports under
    /// `client.group-notice-text-bytes`, and one inside the allowance on the same
    /// reply goes out untouched.
    ///
    /// `LLClientView.HandleGroupNoticesListRequest` (12159-12160) writes `FromName`
    /// and `Subject` through `Util.StringToBytes256`, and both are stored rows:
    /// `os_groups_notices.FromName` and `Subject` are `varchar(255)` at
    /// `os_groups_Store.migrations` 68-69, which counts characters and not bytes,
    /// so 300 bytes is a row the region can hand back and not a rejection.
    /// `string_to_bytes` cut it and said nothing, which `docs/LIMITS.md` 3 asks a
    /// bound to report; the bytes are the pin's either way, and this requires them
    /// to stay the pin's — 254 of the name and the terminator, the same
    /// `Util.StringToBytes256` answers — while the counter moves. The subject here
    /// is inside the allowance, so one reply witnesses both halves.
    ///
    /// The table of every recorded input and the exact cut each one takes is
    /// `notice_text_answers_the_bytes_the_pin_recorded_for_every_str2bytes_case` in
    /// `circuit_groups.rs`; this is the circuit's half, that the field reaching the
    /// scene is the field that gets cut and that the readout leaves the process.
    #[tokio::test]
    async fn the_fifty_nine_reports_a_stored_field_past_the_wire_allowance() {
        use ferroan_protocol::msgs::{GroupNoticesListReply, GroupNoticesListRequest};
        let group = Uuid::from_u128(0x5803);
        let long = "s".repeat(300);
        let server = CircuitServer::bind().await.unwrap();
        server.set_login_scene(Arc::new(move |_agent, call| {
            let result: crate::circuit::SceneResult = match call {
                SceneCall::GroupNoticesList(asked) if asked == group => {
                    Ok(SceneReply::GroupNotices(vec![super::SceneGroupNotice {
                        notice_id: Uuid::from_u128(0xf3),
                        timestamp: 1_700_000_002,
                        from_name: long.clone(),
                        subject: "Stored subject".to_string(),
                        has_attachment: false,
                        asset_type: 0,
                    }]))
                }
                _ => Ok(SceneReply::Missing),
            };
            result.into()
        }));
        let addr = server.local_addr().unwrap();
        let agent = expect_agent();
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(agent, Duration::from_secs(20)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&sock, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&sock, &mut buf, RegionHandshake::ID).await);
        let before = hits(ferroan_diag::CLIENT_GROUP_NOTICE_TEXT_BYTES, "truncate");
        let mut request = GroupNoticesListRequest::default();
        request.agent_data.agent_id = agent.agent_id;
        request.agent_data.session_id = agent.session_id;
        request.data.group_id = group;
        send(&sock, addr, 2, &request, true).await;
        let replies = drain(&sock, &mut buf, Duration::from_secs(1), |packet| {
            (packet.id == GroupNoticesListReply::ID)
                .then(|| packet.decode::<GroupNoticesListReply>().unwrap())
        })
        .await;
        assert_eq!(replies.len(), 1, "one 59 per request");
        let block = &replies[0].data[0];
        assert_eq!(block.notice_id, Uuid::from_u128(0xf3));
        assert_eq!(block.timestamp, 1_700_000_002);
        let mut expected = vec![b's'; 254];
        expected.push(0);
        assert_eq!(
            block.from_name, expected,
            "the stored name is cut to the pin's 254 bytes and terminated, not to \
             the whole row and not short of the bound"
        );
        assert_eq!(
            block.subject, b"Stored subject\0",
            "a field inside the allowance is left alone"
        );
        assert!(
            hits(ferroan_diag::CLIENT_GROUP_NOTICE_TEXT_BYTES, "truncate") > before,
            "the cut left no readout under client.group-notice-text-bytes"
        );
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent.agent_id;
        logout.agent_data.session_id = agent.session_id;
        send(&sock, addr, 3, &logout, true).await;
        assert!(wait_for(&sock, &mut buf, LogoutReply::ID).await);
        task.await.unwrap().unwrap();
    }

    /// The (58)'s reply is one packet however many rows it carries, and the rows
    /// are not bounded by this circuit: `groups.notice-list-rows` admits 4,096 of
    /// them on the region's read, and a `Data` block holding two 255-byte strings
    /// is 534 bytes, so two blocks share one datagram at the 1,200-byte budget and
    /// the window's 256 carry 512 rows. A list past that is refused whole by the
    /// splitter under `udp.split-datagrams`, and the refusal is the message's and
    /// not the circuit's: `send_group_notices` swallows it beside `TooLarge`, as
    /// this file already does in `take_avatar_packets` (3532),
    /// `release_wearables` (4019), `answer_cached_texture` (4648) and
    /// `send_agent_data_update` (4757). Returned instead, it reached the serve
    /// loop's `?` and ended service over one group's notice list, so this drives
    /// two requests over one circuit and requires the second to come back — the
    /// claim the review names, and the one an `is_empty` on the first drain cannot
    /// make.
    #[tokio::test]
    async fn a_notice_list_past_the_split_budget_costs_the_reply_and_not_the_circuit() {
        use ferroan_protocol::msgs::{
            GroupNoticesListReply, GroupNoticesListRequest, group_notices_list_reply,
        };

        const BIG: usize = 1_000;
        const SMALL: usize = 2;
        let big_group = Uuid::from_u128(0x5801);
        let small_group = Uuid::from_u128(0x5802);

        // Two 254-character strings, which `Util.StringToBytes256` puts on the
        // wire as 255 bytes each with the terminator: 16 + 4 for the two fixed
        // fields, one length byte and the text for each string, and 1 + 1 for
        // the flag and the type — 534 bytes a row.
        fn rows(count: usize) -> Vec<super::SceneGroupNotice> {
            (0..count)
                .map(|index| super::SceneGroupNotice {
                    notice_id: Uuid::from_u128(index as u128 + 1),
                    timestamp: 1_700_000_000,
                    from_name: "s".repeat(254),
                    subject: "b".repeat(254),
                    has_attachment: false,
                    asset_type: 0,
                })
                .collect()
        }

        // The packing's own answer rather than a count typed to fit it: 41 fixed
        // bytes (the 6-byte header, the message number and the 32-byte `AgentData`
        // Single, and one count byte for the one section) leave 1,159 for the
        // blocks, two of 534 fit and a third does not, so `BIG` rows need 500
        // datagrams against a budget of 256.
        let mut probe = GroupNoticesListReply::default();
        probe.agent_data.group_id = big_group;
        for row in rows(BIG) {
            let block = group_notices_list_reply::Data {
                notice_id: row.notice_id,
                timestamp: row.timestamp,
                from_name: ferroan_protocol::string_to_bytes(&row.from_name, 255),
                subject: ferroan_protocol::string_to_bytes(&row.subject, 255),
                has_attachment: row.has_attachment,
                asset_type: row.asset_type,
            };
            probe.data.push(block);
        }
        assert!(
            matches!(
                probe.split_datagrams(),
                Err(ferroan_protocol::split::SplitError::TooManyDatagrams { max })
                    if max == ferroan_protocol::split::MAX_DATAGRAMS
            ),
            "the {BIG}-row list is past the whole window, and the packing refuses \
             it at the budget rather than answering a 257th datagram"
        );

        let server = CircuitServer::bind().await.unwrap();
        server.set_login_scene(Arc::new(move |_agent, call| {
            let result: crate::circuit::SceneResult = match call {
                SceneCall::GroupNoticesList(asked) if asked == big_group => {
                    Ok(SceneReply::GroupNotices(rows(BIG)))
                }
                SceneCall::GroupNoticesList(asked) if asked == small_group => {
                    Ok(SceneReply::GroupNotices(rows(SMALL)))
                }
                _ => Ok(SceneReply::Missing),
            };
            result.into()
        }));
        let addr = server.local_addr().unwrap();
        let agent = expect_agent();
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(agent, Duration::from_secs(20)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&sock, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&sock, &mut buf, RegionHandshake::ID).await);

        // The first request: the list past the budget. Nothing of it reaches the
        // wire, and the refusal is reported under the splitter's own id.
        let before = hits(ferroan_diag::UDP_SPLIT_DATAGRAMS, "refuse");
        let mut request = GroupNoticesListRequest::default();
        request.agent_data.agent_id = agent.agent_id;
        request.agent_data.session_id = agent.session_id;
        request.data.group_id = big_group;
        send(&sock, addr, 2, &request, true).await;
        let leaked = drain(&sock, &mut buf, Duration::from_secs(1), |packet| {
            (packet.id == GroupNoticesListReply::ID).then_some(packet.id)
        })
        .await;
        assert!(
            leaked.is_empty(),
            "a list the splitter refused queues nothing, so no part of it can go \
             out: {leaked:?}"
        );
        assert!(
            hits(ferroan_diag::UDP_SPLIT_DATAGRAMS, "refuse") > before,
            "the refused reply reported udp.split-datagrams"
        );

        // The second request on the same circuit, answered: this is the half the
        // review asks for, and the half a test that only watches the refused
        // reply cannot witness.
        let mut request = GroupNoticesListRequest::default();
        request.agent_data.agent_id = agent.agent_id;
        request.agent_data.session_id = agent.session_id;
        request.data.group_id = small_group;
        send(&sock, addr, 4, &request, true).await;
        let replies = drain(&sock, &mut buf, Duration::from_secs(1), |packet| {
            (packet.id == GroupNoticesListReply::ID)
                .then(|| packet.decode::<GroupNoticesListReply>().unwrap())
        })
        .await;
        assert_eq!(
            replies.len(),
            1,
            "the circuit is still serving a request after a refused reply"
        );
        assert_eq!(
            replies[0].agent_data.group_id, small_group,
            "the answer is the second request's own group"
        );
        assert_eq!(replies[0].data.len(), SMALL);

        // And the circuit is still a circuit: the logout the pin answers is
        // answered here, which is the same claim a third way.
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent.agent_id;
        logout.agent_data.session_id = agent.session_id;
        send(&sock, addr, 5, &logout, true).await;
        assert!(wait_for(&sock, &mut buf, LogoutReply::ID).await);
        task.await.unwrap().unwrap();
    }

    /// The `out key=value` lines of one recorded case, each value running to the
    /// end of its line as `fixtures/group-notices/group-notices.txt`'s own
    /// header says. Only the `out` side is read here: the rig's inputs are
    /// quoted back in it, and the header promises every recorded string, count
    /// and byte comes from the pin or from the OpenMetaverse assembly.
    fn fixture_out(case: &str) -> Vec<(String, String)> {
        let text = include_str!("../../../fixtures/group-notices/group-notices.txt");
        let mut pairs = Vec::new();
        let mut inside = false;
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("case ") {
                inside = rest == case || rest.starts_with(&format!("{case} "));
                continue;
            }
            if !inside {
                continue;
            }
            if let Some((key, value)) = line
                .strip_prefix("out ")
                .and_then(|body| body.split_once('='))
            {
                pairs.push((key.to_owned(), value.to_owned()));
            }
        }
        assert!(!pairs.is_empty(), "the fixture holds no case {case}");
        pairs
    }

    /// Cases 9 and 10 of that fixture: the pin's `HandleGroupNoticesListRequest`
    /// (12135-12167) answering the rig's non-member with the three rows the
    /// rig's connector held, and the rig draining the one datagram that came
    /// back and decoding it. Ferroan's circuit has to answer the same request
    /// with the same bytes in the same fields — the requester as
    /// `AgentData.AgentID`, the request's own group as `AgentData.GroupID`, and
    /// every row's six fields in the connector's order with nothing truncated.
    /// The arrays compared here are the pin's own, read back off its own wire.
    #[tokio::test]
    async fn the_fifty_nine_carries_the_bytes_the_pin_put_on_its_wire() {
        use ferroan_protocol::msgs::{GroupNoticesListReply, GroupNoticesListRequest};

        let recorded = fixture_out("10");
        let text = |key: &str| {
            recorded
                .iter()
                .find(|(found, _)| found == key)
                .unwrap_or_else(|| panic!("the recorded case has no {key}"))
                .1
                .clone()
        };
        let number = |key: &str| text(key).parse::<u32>().expect("a recorded number");
        let id = |key: &str| Uuid::parse_str(&text(key)).expect("a recorded identifier");
        let bytes = |key: &str| {
            text(key)
                .as_bytes()
                .chunks(2)
                .map(|pair| {
                    let hex = std::str::from_utf8(pair).expect("ascii hex");
                    u8::from_str_radix(hex, 16).expect("a recorded hex pair")
                })
                .collect::<Vec<u8>>()
        };

        let rows = usize::try_from(number("wire_0_reply_rows")).expect("a row count");
        let mut notices = Vec::new();
        for index in 0..rows {
            let prefix = format!("wire_0_row{index}_");
            notices.push(super::SceneGroupNotice {
                notice_id: id(&format!("{prefix}notice_id")),
                timestamp: number(&format!("{prefix}timestamp")),
                from_name: text(&format!("{prefix}from_name_text")),
                subject: text(&format!("{prefix}subject_text")),
                has_attachment: text(&format!("{prefix}has_attachment")) == "1",
                asset_type: u8::try_from(number(&format!("{prefix}asset_type")))
                    .expect("an asset type fits a byte"),
            });
        }
        assert_eq!(rows, 3, "the rig gave the connector three notices");
        let requester = id("wire_0_reply_agent_id");
        let group = id("wire_0_reply_group_id");
        let session = Uuid::from_u128(2);

        let server = CircuitServer::bind().await.unwrap();
        let asked = group;
        server.set_login_scene(Arc::new(move |_agent, call| {
            let result: crate::circuit::SceneResult = match call {
                SceneCall::GroupNoticesList(listed) if listed == asked => {
                    Ok(SceneReply::GroupNotices(notices.clone()))
                }
                _ => Ok(SceneReply::Missing),
            };
            result.into()
        }));
        let addr = server.local_addr().unwrap();
        let expect = CircuitExpect {
            agent_id: requester,
            session_id: session,
            generation: Uuid::nil(),
            circuit_code: 42,
            region_id: Uuid::from_u128(9),
        };
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(expect, Duration::from_secs(20)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(
            &sock,
            addr,
            1,
            &use_circuit(requester.as_u128(), session.as_u128(), 42),
            true,
        )
        .await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&sock, &mut buf, RegionHandshake::ID).await);

        let mut request = GroupNoticesListRequest::default();
        request.agent_data.agent_id = requester;
        request.agent_data.session_id = session;
        request.data.group_id = group;
        send(&sock, addr, 2, &request, true).await;
        let replies = drain(&sock, &mut buf, Duration::from_secs(1), |packet| {
            (packet.id == GroupNoticesListReply::ID)
                .then(|| packet.decode::<GroupNoticesListReply>().unwrap())
        })
        .await;
        assert_eq!(replies.len(), 1, "one 59 per request, however many rows");
        let reply = &replies[0];
        assert_eq!(
            reply.agent_data.agent_id, requester,
            "out reply_agent_id_is_the_requester=1"
        );
        assert_eq!(
            reply.agent_data.group_id, group,
            "out reply_group_id_is_the_echo=1"
        );
        assert_eq!(reply.data.len(), rows, "out reply_rows_are_not_truncated=1");
        for (index, row) in reply.data.iter().enumerate() {
            let prefix = format!("wire_0_row{index}_");
            assert_eq!(row.notice_id, id(&format!("{prefix}notice_id")));
            assert_eq!(row.timestamp, number(&format!("{prefix}timestamp")));
            assert_eq!(
                row.from_name,
                bytes(&format!("{prefix}from_name")),
                "the name the pin wrote, NUL included"
            );
            assert_eq!(
                row.subject,
                bytes(&format!("{prefix}subject")),
                "the subject the pin wrote, NUL included"
            );
            assert_eq!(
                row.has_attachment,
                text(&format!("{prefix}has_attachment")) == "1"
            );
            assert_eq!(
                row.asset_type,
                u8::try_from(number(&format!("{prefix}asset_type"))).expect("a byte")
            );
        }
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = requester;
        logout.agent_data.session_id = session;
        send(&sock, addr, 3, &logout, true).await;
        assert!(wait_for(&sock, &mut buf, LogoutReply::ID).await);
        task.await.unwrap().unwrap();
    }

    /// The (60) reaches the scene and answers with no packet:
    /// `HandleGroupNoticeRequest` (12169-12176) is `void` after the module call,
    /// so the only thing a viewer gets back for it is the region's side effect,
    /// the (37) instant message the module composes and hands to
    /// `OutgoingInstantMessage` (1656-1665) on the door the region owns. That
    /// message has its own end-to-end witness —
    /// `a_60_notice_request_reads_the_stored_row_and_leaves_the_message_on_the_viewers_circuit`
    /// in `crates/ferroan-region/src/main.rs`, which reads case 7a of
    /// [fixtures/group-notices/group-notices.txt](../../../fixtures/group-notices/group-notices.txt)
    /// and drives the (60) over the region's own circuit — so what this test
    /// compares is the recorded call, the socket, and the logout reply: the
    /// notice id arrives whole, and nothing the viewer would act on comes back.
    ///
    /// The socket half is a bounded drain that classifies every packet, as the
    /// money silence window above does, and not a `wait_for` on the logout: that
    /// wait discards any datagram whose id is not the one it waits for
    /// (`wait_for` below), so a stray packet on this socket left the test green.
    /// Changing `request_group_notice`'s reply mapper from `|_| None` to one
    /// that queues an empty (59) for every request is exactly such a stray
    /// packet, and this window fails on it by id. Ordinary circuit traffic is
    /// allowed through and printed with the failure, so a reader can see the
    /// window was not simply empty.
    #[tokio::test]
    async fn a_group_notice_request_reaches_the_scene_and_queues_no_packet() {
        use ferroan_protocol::msgs::GroupNoticeRequest;
        let notice = Uuid::from_u128(0x60);
        let asked = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen = Arc::clone(&asked);
        let server = CircuitServer::bind().await.unwrap();
        server.set_login_scene(Arc::new(move |_agent, call| {
            let result: crate::circuit::SceneResult = match call {
                SceneCall::GroupNotice(id) => {
                    seen.lock().unwrap().push(format!("notice {id}"));
                    Ok(SceneReply::Applied)
                }
                _ => Ok(SceneReply::Missing),
            };
            result.into()
        }));
        let addr = server.local_addr().unwrap();
        let agent = expect_agent();
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(agent, Duration::from_secs(20)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&sock, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&sock, &mut buf, RegionHandshake::ID).await);
        let mut request = GroupNoticeRequest::default();
        request.agent_data.agent_id = agent.agent_id;
        request.agent_data.session_id = agent.session_id;
        request.data.group_notice_id = notice;
        send(&sock, addr, 2, &request, true).await;
        let mut reached = false;
        for _ in 0..200 {
            let recorded = asked.lock().unwrap().clone();
            if recorded.len() == 1 {
                assert_eq!(
                    recorded[0],
                    format!("notice {notice}"),
                    "the notice id arrives as the packet carried it"
                );
                reached = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(reached, "the packet reached the scene");
        // The window opens once the call is recorded, so a reply a stray mapper
        // queued lands inside it rather than before it.
        let window = drain(&sock, &mut buf, Duration::from_secs(1), |packet| {
            Some(classify(packet.id))
        })
        .await;
        let replies: Vec<ferroan_protocol::MsgId> = window
            .iter()
            .filter_map(|packet| match packet {
                Seen::Application(id) => Some(*id),
                Seen::Housekeeping(_) => None,
            })
            .collect();
        assert!(
            replies.is_empty(),
            "the pin's `HandleGroupNoticeRequest` is void and the circuit queues \
             nothing for a (60), so no application reply may go out: {replies:?} \
             (the window saw {window:?})"
        );
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent.agent_id;
        logout.agent_data.session_id = agent.session_id;
        send(&sock, addr, 3, &logout, true).await;
        assert!(wait_for(&sock, &mut buf, LogoutReply::ID).await);
        task.await.unwrap().unwrap();
    }

    /// `GroupProfileRequest` (351) answers the 352 once. A repeat of the same
    /// group inside the ten-second window is dropped before the bridge is
    /// posted, because `LLClientView.HandleGroupProfileRequest` stamps the
    /// request at 11892-11893 before it reads the service at 11901; a repeat of
    /// a *different* group is not, since the stamp holds one id only (11889).
    #[tokio::test]
    async fn a_group_profile_request_is_answered_once_per_group_per_window() {
        use ferroan_protocol::msgs::{GroupProfileReply, GroupProfileRequest};
        let east = Uuid::from_u128(0x0a);
        let west = Uuid::from_u128(0x0b);
        let server = CircuitServer::bind().await.unwrap();
        server.set_login_scene(Arc::new(move |_agent, call| {
            let result: crate::circuit::SceneResult = match call {
                SceneCall::GroupProfile(group) => {
                    let name = if group == east { "East" } else { "West" };
                    Ok(SceneReply::GroupProfile(super::SceneGroupProfile {
                        group_id: group,
                        name: name.to_string(),
                        charter: "A charter".to_string(),
                        show_in_list: true,
                        member_title: "Member".to_string(),
                        powers_mask: 33554440,
                        insignia_id: Uuid::from_u128(0xbb),
                        founder_id: Uuid::from_u128(0xcc),
                        membership_fee: 0,
                        open_enrollment: false,
                        money: 0,
                        membership_count: 12,
                        roles_count: 3,
                        allow_publish: true,
                        mature_publish: false,
                        owner_role: Uuid::from_u128(0xdd),
                    }))
                }
                _ => Ok(SceneReply::Missing),
            };
            result.into()
        }));
        let addr = server.local_addr().unwrap();
        let agent = expect_agent();
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(agent, Duration::from_secs(20)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&sock, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&sock, &mut buf, RegionHandshake::ID).await);
        let mut first_request = GroupProfileRequest::default();
        first_request.agent_data.agent_id = agent.agent_id;
        first_request.agent_data.session_id = agent.session_id;
        first_request.group_data.group_id = east;
        send(&sock, addr, 2, &first_request, true).await;
        let first = drain(&sock, &mut buf, Duration::from_secs(1), |packet| {
            (packet.id == GroupProfileReply::ID)
                .then(|| packet.decode::<GroupProfileReply>().unwrap())
        })
        .await;
        assert_eq!(first.len(), 1, "the first request is answered");
        assert_eq!(first[0].group_data.name, b"East\0");
        assert_eq!(first[0].agent_data.agent_id, agent.agent_id);
        assert_eq!(first[0].group_data.charter, b"A charter\0");
        assert!(first[0].group_data.show_in_list);
        assert_eq!(first[0].group_data.member_title, b"Member\0");
        assert_eq!(first[0].group_data.powers_mask, 33554440);
        assert_eq!(first[0].group_data.membership_fee, 0);
        assert!(!first[0].group_data.open_enrollment);
        assert_eq!(first[0].group_data.money, 0);
        assert_eq!(first[0].group_data.group_membership_count, 12);
        assert_eq!(first[0].group_data.group_roles_count, 3);
        assert!(first[0].group_data.allow_publish);
        assert!(!first[0].group_data.mature_publish);
        // The same group again inside the window: nothing goes out.
        send(&sock, addr, 3, &first_request, true).await;
        let repeat = drain(&sock, &mut buf, Duration::from_millis(600), |packet| {
            (packet.id == GroupProfileReply::ID)
                .then(|| packet.decode::<GroupProfileReply>().unwrap())
        })
        .await;
        assert!(
            repeat.is_empty(),
            "the same group inside ten seconds is dropped"
        );
        // A different group is not: the stamp holds one id (11889).
        first_request.group_data.group_id = west;
        send(&sock, addr, 4, &first_request, true).await;
        let other = drain(&sock, &mut buf, Duration::from_secs(1), |packet| {
            (packet.id == GroupProfileReply::ID)
                .then(|| packet.decode::<GroupProfileReply>().unwrap())
        })
        .await;
        assert_eq!(other.len(), 1, "another group is answered");
        assert_eq!(other[0].group_data.name, b"West\0");
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent.agent_id;
        logout.agent_data.session_id = agent.session_id;
        send(&sock, addr, 5, &logout, true).await;
        assert!(wait_for(&sock, &mut buf, LogoutReply::ID).await);
        task.await.unwrap().unwrap();
    }

    /// The seven-second rewind, which the test above cannot see. It repeats the
    /// answered group inside 600 ms, and both windows drop that: the rewound one
    /// leaves three seconds from the reply, and the un-rewound one from the
    /// request leaves ten, so 600 ms is inside either and nothing would fail if
    /// [`State::rewind_group_profile_quiet`] were deleted. The two windows part
    /// company later, so this re-asks the answered group at six seconds: past
    /// the three the rewind leaves and inside the ten the request stamped. Only
    /// the rewind answers it.
    ///
    /// The stamp is written when the circuit reads the request
    /// (`LLClientView.cs` 11892-11893) and the hold covers one id (11889); the
    /// rewind runs after a reply actually went out (11937-11938), which is why a
    /// group with no row keeps the full ten from its request and is the case the
    /// next test holds. This scene answers at once, so the request and the reply
    /// share an instant and the two instants the rewind can be taken from agree;
    /// the test after it delays the reply and so separates them.
    #[tokio::test]
    async fn an_answered_group_profile_is_quiet_from_its_reply_not_its_request() {
        use ferroan_protocol::msgs::{GroupProfileReply, GroupProfileRequest};
        let east = Uuid::from_u128(0x0c);
        let server = CircuitServer::bind().await.unwrap();
        server.set_login_scene(Arc::new(move |_agent, call| {
            let result: crate::circuit::SceneResult = match call {
                SceneCall::GroupProfile(group) if group == east => {
                    Ok(SceneReply::GroupProfile(super::SceneGroupProfile {
                        group_id: group,
                        name: "East".to_string(),
                        charter: "A charter".to_string(),
                        show_in_list: true,
                        member_title: "Member".to_string(),
                        powers_mask: 33554440,
                        insignia_id: Uuid::from_u128(0xbb),
                        founder_id: Uuid::from_u128(0xcc),
                        membership_fee: 0,
                        open_enrollment: false,
                        money: 0,
                        membership_count: 12,
                        roles_count: 3,
                        allow_publish: true,
                        mature_publish: false,
                        owner_role: Uuid::from_u128(0xdd),
                    }))
                }
                _ => Ok(SceneReply::Missing),
            };
            result.into()
        }));
        let addr = server.local_addr().unwrap();
        let agent = expect_agent();
        let serving = server.clone();
        // Longer than the sibling's twenty: this test spends six seconds of them
        // on the rewind's own arithmetic, and a loaded host stretches the
        // handshake and the two drains around it.
        let task =
            tokio::spawn(async move { serving.serve_one(agent, Duration::from_secs(40)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&sock, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&sock, &mut buf, RegionHandshake::ID).await);
        let mut request = GroupProfileRequest::default();
        request.agent_data.agent_id = agent.agent_id;
        request.agent_data.session_id = agent.session_id;
        request.group_data.group_id = east;
        // The clock the circuit's own stamp starts from: taken before the packet
        // goes out, so it reads a few milliseconds early and the six seconds
        // below carry that much extra margin rather than less.
        let asked = Instant::now();
        send(&sock, addr, 2, &request, true).await;
        let first = drain(&sock, &mut buf, Duration::from_secs(1), |packet| {
            (packet.id == GroupProfileReply::ID)
                .then(|| packet.decode::<GroupProfileReply>().unwrap())
        })
        .await;
        assert_eq!(first.len(), 1, "the first request is answered");
        // Six seconds from the request, whichever way the first drain went: the
        // rewind leaves three from the reply, so this is past it, and the quiet
        // window runs ten from the stamp, so this is inside it.
        let left = Duration::from_secs(6).saturating_sub(asked.elapsed());
        if !left.is_zero() {
            tokio::time::sleep(left).await;
        }
        send(&sock, addr, 3, &request, true).await;
        let again = drain(&sock, &mut buf, Duration::from_secs(1), |packet| {
            (packet.id == GroupProfileReply::ID)
                .then(|| packet.decode::<GroupProfileReply>().unwrap())
        })
        .await;
        assert_eq!(
            again.len(),
            1,
            "six seconds on the answered group is answered again, which only \
             the rewind's three seconds from the reply allows; the un-rewound \
             ten from the request would drop it"
        );
        assert_eq!(again[0].group_data.name, b"East\0");
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent.agent_id;
        logout.agent_data.session_id = agent.session_id;
        send(&sock, addr, 4, &logout, true).await;
        assert!(wait_for(&sock, &mut buf, LogoutReply::ID).await);
        task.await.unwrap().unwrap();
    }

    /// The rewind's own basis, which the test above cannot reach: a scene that
    /// answers at once puts the request instant and the reply instant in the
    /// same place, so the two windows the rewind could be taken from agree. This
    /// one answers four seconds after its request — a groups call runs until the
    /// 30 s call timeout, and the pin's `Util.GetTimeStampMS()` at
    /// `LLClientView.cs` 11937 reads the clock when the reply is sent — and
    /// re-asks at five. Three seconds from the reply is seven from the request,
    /// so the repeat is dropped; three seconds from the request closed at three,
    /// and the refusal the pin gives would become an answer.
    ///
    /// The first 352 is what keeps this from passing on a scene that never
    /// replies: with no reply at all the request's own stamp drops the repeat
    /// too.
    #[tokio::test]
    async fn a_group_profile_answered_seconds_after_its_request_is_quiet_from_its_reply() {
        use ferroan_protocol::msgs::{GroupProfileReply, GroupProfileRequest};
        let east = Uuid::from_u128(0x0f);
        // The scene answers the first profile it is asked for four seconds
        // later — that reply is the one the rewind is taken from — and any
        // later one at once, so a repeat that is answered at all turns up
        // inside a short drain rather than a four-second one.
        let answered_first = AtomicUsize::new(0);
        let server = CircuitServer::bind().await.unwrap();
        server.set_login_scene(Arc::new(move |_agent, call| {
            let SceneCall::GroupProfile(group) = call else {
                return super::SceneAnswer::Ready(Ok(SceneReply::Missing));
            };
            let reply = SceneReply::GroupProfile(super::SceneGroupProfile {
                group_id: group,
                name: "East".to_string(),
                charter: "A charter".to_string(),
                show_in_list: true,
                member_title: "Member".to_string(),
                powers_mask: 33554440,
                insignia_id: Uuid::from_u128(0xbb),
                founder_id: Uuid::from_u128(0xcc),
                membership_fee: 0,
                open_enrollment: false,
                money: 0,
                membership_count: 12,
                roles_count: 3,
                allow_publish: true,
                mature_publish: false,
                owner_role: Uuid::from_u128(0xdd),
            });
            let delay = if answered_first.fetch_add(1, Ordering::SeqCst) == 0 {
                Duration::from_secs(4)
            } else {
                Duration::from_secs(0)
            };
            super::SceneAnswer::wait(async move {
                tokio::time::sleep(delay).await;
                Ok(reply)
            })
        }));
        let addr = server.local_addr().unwrap();
        let agent = expect_agent();
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(agent, Duration::from_secs(20)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&sock, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&sock, &mut buf, RegionHandshake::ID).await);
        let mut request = GroupProfileRequest::default();
        request.agent_data.agent_id = agent.agent_id;
        request.agent_data.session_id = agent.session_id;
        request.group_data.group_id = east;
        let asked = Instant::now();
        send(&sock, addr, 2, &request, true).await;
        // The reply is four seconds out, so the drain opens after it and reads
        // it rather than waiting for it.
        sleep_until(asked, Duration::from_millis(4200)).await;
        let first = drain(&sock, &mut buf, Duration::from_millis(800), |packet| {
            (packet.id == GroupProfileReply::ID)
                .then(|| packet.decode::<GroupProfileReply>().unwrap())
        })
        .await;
        assert_eq!(first.len(), 1, "the late reply is answered");
        assert_eq!(first[0].group_data.name, b"East\0");
        // The drain above ran to five seconds from the request: inside the three
        // the reply's rewind leaves, outside the three the request's would.
        send(&sock, addr, 3, &request, true).await;
        let again = drain(&sock, &mut buf, Duration::from_millis(1200), |packet| {
            (packet.id == GroupProfileReply::ID)
                .then(|| packet.decode::<GroupProfileReply>().unwrap())
        })
        .await;
        assert!(
            again.is_empty(),
            "five seconds on the answered group is dropped, which only a rewind \
             taken from the reply's own instant allows; taken from the request \
             the window had closed at three and the repeat would be answered"
        );
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent.agent_id;
        logout.agent_data.session_id = agent.session_id;
        send(&sock, addr, 4, &logout, true).await;
        assert!(wait_for(&sock, &mut buf, LogoutReply::ID).await);
        task.await.unwrap().unwrap();
    }

    /// The guard the pin's `grpID.Equals` at `LLClientView.cs` 11937 puts on the
    /// rewind, and which no single-group test can reach: a late reply must not
    /// move the stamp another group's request wrote. East is asked first and
    /// answered two seconds later; west is asked at eight tenths of a second and
    /// answered at one and two tenths, so the stamp holds west when east's reply
    /// lands. West is re-asked at three seconds, past the seven a second rewind
    /// would have left on west's stamp and inside the three its own reply left.
    /// The pin answers nothing; a rewind that runs without comparing the reply's
    /// id answers it.
    ///
    /// The two 352s this waits for are what keeps it from passing on a scene
    /// that never replies — with no reply at all west's own request stamp would
    /// drop the repeat as well.
    #[tokio::test]
    async fn a_late_profile_reply_does_not_rewind_another_groups_quiet_stamp() {
        use ferroan_protocol::msgs::{GroupProfileReply, GroupProfileRequest};
        let east = Uuid::from_u128(0x10);
        let west = Uuid::from_u128(0x11);
        let server = CircuitServer::bind().await.unwrap();
        // The two delays are the test's clock: west answers in four tenths of a
        // second of its own request and east in two of its own, so east's reply
        // is the late one and lands while the stamp still holds west.
        server.set_login_scene(Arc::new(move |_agent, call| {
            let SceneCall::GroupProfile(group) = call else {
                return super::SceneAnswer::Ready(Ok(SceneReply::Missing));
            };
            let delay = if group == east {
                Duration::from_secs(2)
            } else if group == west {
                Duration::from_millis(400)
            } else {
                return super::SceneAnswer::Ready(Ok(SceneReply::Missing));
            };
            let reply = SceneReply::GroupProfile(super::SceneGroupProfile {
                group_id: group,
                name: if group == east { "East" } else { "West" }.to_string(),
                charter: "A charter".to_string(),
                show_in_list: true,
                member_title: "Member".to_string(),
                powers_mask: 33554440,
                insignia_id: Uuid::from_u128(0xbb),
                founder_id: Uuid::from_u128(0xcc),
                membership_fee: 0,
                open_enrollment: false,
                money: 0,
                membership_count: 12,
                roles_count: 3,
                allow_publish: true,
                mature_publish: false,
                owner_role: Uuid::from_u128(0xdd),
            });
            super::SceneAnswer::wait(async move {
                tokio::time::sleep(delay).await;
                Ok(reply)
            })
        }));
        let addr = server.local_addr().unwrap();
        let agent = expect_agent();
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(agent, Duration::from_secs(20)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&sock, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&sock, &mut buf, RegionHandshake::ID).await);
        let mut request = GroupProfileRequest::default();
        request.agent_data.agent_id = agent.agent_id;
        request.agent_data.session_id = agent.session_id;
        request.group_data.group_id = east;
        let asked = Instant::now();
        send(&sock, addr, 2, &request, true).await;
        request.group_data.group_id = west;
        sleep_until(asked, Duration::from_millis(800)).await;
        send(&sock, addr, 3, &request, true).await;
        // Both replies are in by here, west at 1.2 s from the first request and
        // east at 2.0 s, so the late one has landed on a stamp that holds west.
        sleep_until(asked, Duration::from_millis(2200)).await;
        let both = drain(&sock, &mut buf, Duration::from_millis(600), |packet| {
            (packet.id == GroupProfileReply::ID)
                .then(|| packet.decode::<GroupProfileReply>().unwrap())
        })
        .await;
        assert_eq!(both.len(), 2, "both groups are answered before the repeat");
        // Three seconds from the first request, which the drain above reached.
        send(&sock, addr, 4, &request, true).await;
        let again = drain(&sock, &mut buf, Duration::from_millis(1200), |packet| {
            (packet.id == GroupProfileReply::ID)
                .then(|| packet.decode::<GroupProfileReply>().unwrap())
        })
        .await;
        assert!(
            again.is_empty(),
            "the repeat of west inside the three its own reply left is dropped; \
             east's late reply moved that stamp seven seconds further back, and \
             the pin's id comparison keeps it there"
        );
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent.agent_id;
        logout.agent_data.session_id = agent.session_id;
        send(&sock, addr, 5, &logout, true).await;
        assert!(wait_for(&sock, &mut buf, LogoutReply::ID).await);
        task.await.unwrap().unwrap();
    }

    /// A group the region holds no row for answers [`SceneReply::Missing`],
    /// which is the pin's "don't send broken data" return at 11903-11904
    /// reached from the region: no 352 goes out, and the connection lives.
    #[tokio::test]
    async fn a_group_profile_request_for_a_group_with_no_row_is_unanswered() {
        use ferroan_protocol::msgs::{GroupProfileReply, GroupProfileRequest};
        let server = CircuitServer::bind().await.unwrap();
        server.set_login_scene(Arc::new(|_agent, _call| {
            let result: crate::circuit::SceneResult = Ok(SceneReply::Missing);
            result.into()
        }));
        let addr = server.local_addr().unwrap();
        let agent = expect_agent();
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(agent, Duration::from_secs(20)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&sock, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&sock, &mut buf, RegionHandshake::ID).await);
        let mut request = GroupProfileRequest::default();
        request.agent_data.agent_id = agent.agent_id;
        request.agent_data.session_id = agent.session_id;
        request.group_data.group_id = Uuid::from_u128(0x0a);
        send(&sock, addr, 2, &request, true).await;
        let replies = drain(&sock, &mut buf, Duration::from_millis(600), |packet| {
            (packet.id == GroupProfileReply::ID)
                .then(|| packet.decode::<GroupProfileReply>().unwrap())
        })
        .await;
        assert!(replies.is_empty(), "no group, no 352");
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent.agent_id;
        logout.agent_data.session_id = agent.session_id;
        send(&sock, addr, 3, &logout, true).await;
        assert!(wait_for(&sock, &mut buf, LogoutReply::ID).await);
        task.await.unwrap().unwrap();
    }

    /// The three ownership packets post as scene calls once the region armed
    /// the groups module (Q746): the release (212) and reclaim (208) always,
    /// and the deed (207) with the flag on. The recorder names each call in
    /// the order the circuit processed them, so the packet order on the wire
    /// is the order the frame is told.
    #[tokio::test]
    async fn the_three_parcel_ownership_packets_post_with_the_groups_module() {
        use ferroan_protocol::msgs::{ParcelDeedToGroup, ParcelReclaim, ParcelRelease};
        let server = CircuitServer::bind().await.unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let recorder = Arc::clone(&seen);
        server.set_login_scene(Arc::new(move |_agent, call| {
            match call {
                SceneCall::ParcelRelease { local_id } => {
                    recorder.lock().unwrap().push(format!("release:{local_id}"));
                }
                SceneCall::ParcelReclaim { local_id } => {
                    recorder.lock().unwrap().push(format!("reclaim:{local_id}"));
                }
                SceneCall::ParcelDeedToGroup { local_id, group_id } => {
                    recorder
                        .lock()
                        .unwrap()
                        .push(format!("deed:{local_id}:{group_id}"));
                }
                _ => {}
            }
            let result: crate::circuit::SceneResult = Ok(SceneReply::Missing);
            result.into()
        }));
        server.set_groups_module(true);
        let addr = server.local_addr().unwrap();
        let agent = expect_agent();
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(agent, Duration::from_secs(20)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&sock, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&sock, &mut buf, RegionHandshake::ID).await);

        let group = Uuid::from_u128(0x0c);
        let mut release = ParcelRelease::default();
        release.agent_data.agent_id = agent.agent_id;
        release.agent_data.session_id = agent.session_id;
        release.data.local_id = 7;
        send(&sock, addr, 2, &release, true).await;
        let mut reclaim = ParcelReclaim::default();
        reclaim.agent_data.agent_id = agent.agent_id;
        reclaim.agent_data.session_id = agent.session_id;
        reclaim.data.local_id = 8;
        send(&sock, addr, 3, &reclaim, true).await;
        let mut deed = ParcelDeedToGroup::default();
        deed.agent_data.agent_id = agent.agent_id;
        deed.agent_data.session_id = agent.session_id;
        deed.data.local_id = 9;
        deed.data.group_id = group;
        send(&sock, addr, 4, &deed, true).await;

        let deadline = Instant::now() + Duration::from_secs(2);
        let mut calls = seen.lock().unwrap().clone();
        while calls.len() < 3 && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(20)).await;
            calls = seen.lock().unwrap().clone();
        }
        assert_eq!(
            calls,
            vec![
                "release:7".to_string(),
                "reclaim:8".to_string(),
                format!("deed:9:{group}"),
            ],
            "all three posted, in the order the wire carried them"
        );
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent.agent_id;
        logout.agent_data.session_id = agent.session_id;
        send(&sock, addr, 5, &logout, true).await;
        assert!(wait_for(&sock, &mut buf, LogoutReply::ID).await);
        task.await.unwrap().unwrap();
    }

    /// The shipped configuration leaves the groups module unregistered:
    /// `HandleParcelDeedToGroup` (`LLClientView.cs` 12126-12133) returns
    /// before decoding while `m_GroupsModule is null`, so the 207 deed packet
    /// posts nothing — while the release (212) and reclaim (208) packets,
    /// whose handlers check no module (10963-10973), still post. The deed is
    /// sent between the other two, so once the reclaim is recorded the deed's
    /// absence is past proof: the circuit already processed its slot.
    #[tokio::test]
    async fn a_parcel_deed_packet_is_dropped_without_the_groups_module() {
        use ferroan_protocol::msgs::{ParcelDeedToGroup, ParcelReclaim, ParcelRelease};
        let server = CircuitServer::bind().await.unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let recorder = Arc::clone(&seen);
        server.set_login_scene(Arc::new(move |_agent, call| {
            match call {
                SceneCall::ParcelRelease { .. } => {
                    recorder.lock().unwrap().push("release".to_string());
                }
                SceneCall::ParcelReclaim { .. } => {
                    recorder.lock().unwrap().push("reclaim".to_string());
                }
                SceneCall::ParcelDeedToGroup { .. } => {
                    recorder.lock().unwrap().push("deed".to_string());
                }
                _ => {}
            }
            let result: crate::circuit::SceneResult = Ok(SceneReply::Missing);
            result.into()
        }));
        // No `set_groups_module`: the shipped default, false.
        let addr = server.local_addr().unwrap();
        let agent = expect_agent();
        let serving = server.clone();
        let task =
            tokio::spawn(async move { serving.serve_one(agent, Duration::from_secs(20)).await });
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&sock, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        assert!(wait_for(&sock, &mut buf, RegionHandshake::ID).await);

        let mut release = ParcelRelease::default();
        release.agent_data.agent_id = agent.agent_id;
        release.agent_data.session_id = agent.session_id;
        release.data.local_id = 7;
        send(&sock, addr, 2, &release, true).await;
        let mut deed = ParcelDeedToGroup::default();
        deed.agent_data.agent_id = agent.agent_id;
        deed.agent_data.session_id = agent.session_id;
        deed.data.local_id = 9;
        deed.data.group_id = Uuid::from_u128(0x0c);
        send(&sock, addr, 3, &deed, true).await;
        let mut reclaim = ParcelReclaim::default();
        reclaim.agent_data.agent_id = agent.agent_id;
        reclaim.agent_data.session_id = agent.session_id;
        reclaim.data.local_id = 8;
        send(&sock, addr, 4, &reclaim, true).await;

        let deadline = Instant::now() + Duration::from_secs(2);
        let mut calls = seen.lock().unwrap().clone();
        while !calls.iter().any(|call| call == "reclaim") && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(20)).await;
            calls = seen.lock().unwrap().clone();
        }
        assert_eq!(
            calls,
            vec!["release".to_string(), "reclaim".to_string()],
            "the deed posted nothing without the groups module"
        );
        let mut logout = LogoutRequest::default();
        logout.agent_data.agent_id = agent.agent_id;
        logout.agent_data.session_id = agent.session_id;
        send(&sock, addr, 5, &logout, true).await;
        assert!(wait_for(&sock, &mut buf, LogoutReply::ID).await);
        task.await.unwrap().unwrap();
    }

    async fn wait_for(sock: &UdpSocket, buf: &mut [u8], id: ferroan_protocol::MsgId) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(2) {
            if let Some(packet) = recv(sock, buf, Duration::from_millis(200)).await
                && packet.id == id
            {
                return true;
            }
        }
        false
    }

    async fn wait_for_chat(
        sock: &UdpSocket,
        addr: SocketAddr,
        buf: &mut [u8],
    ) -> ferroan_protocol::IncomingPacket {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(2) {
            if let Some(packet) = recv(sock, buf, Duration::from_millis(200)).await
                && packet.id == ChatFromSimulator::ID
            {
                let ack = PacketAck {
                    packets: vec![ferroan_protocol::msgs::packet_ack::Packets {
                        id: packet.sequence,
                    }],
                    ..Default::default()
                };
                send(sock, addr, 0, &ack, false).await;
                return packet;
            }
        }
        panic!("ChatFromSimulator did not arrive");
    }

    #[tokio::test]
    async fn an_unacked_handshake_is_resent_and_not_sent_twice() {
        let server = CircuitServer::bind().await.unwrap();
        let addr = server.local_addr().unwrap();
        let expect = expect_agent();
        let running =
            tokio::spawn(async move { server.serve_one(expect, Duration::from_secs(4)).await });
        let viewer = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&viewer, addr, 1, &use_circuit(1, 2, 42), true).await;
        // Same sequence again: a viewer resend, not a second circuit.
        send(&viewer, addr, 1, &use_circuit(1, 2, 42), true).await;

        let mut buf = [0u8; 4096];
        let mut handshake_seq = None;
        let mut resent = false;
        let mut packet_acks = 0u32;
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(1400) {
            let Some(packet) = recv(&viewer, &mut buf, Duration::from_millis(100)).await else {
                continue;
            };
            if packet.id == PacketAck::ID {
                packet_acks += 1;
                assert!(!packet.resent());
            }
            if packet.id == RegionHandshake::ID {
                match handshake_seq {
                    None => handshake_seq = Some(packet.sequence),
                    Some(seq) => assert_eq!(packet.sequence, seq, "a second handshake was sent"),
                }
                if packet.resent() {
                    resent = true;
                }
            }
        }
        assert!(handshake_seq.is_some(), "missing RegionHandshake");
        assert!(resent, "RegionHandshake was not resent");
        assert!(packet_acks >= 1, "UseCircuitCode was not acked");

        let mut request = LogoutRequest::default();
        request.agent_data.agent_id = Uuid::from_u128(1);
        request.agent_data.session_id = Uuid::from_u128(2);
        send(&viewer, addr, 2, &request, true).await;
        let start = Instant::now();
        let mut saw_logout = false;
        while !saw_logout && start.elapsed() < Duration::from_secs(2) {
            if let Some(packet) = recv(&viewer, &mut buf, Duration::from_millis(200)).await
                && packet.id == LogoutReply::ID
            {
                saw_logout = true;
            }
        }
        assert!(saw_logout);
        running.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn foreign_use_circuit_code_is_acked_and_served_next() {
        let server = std::sync::Arc::new(CircuitServer::bind().await.unwrap());
        let addr = server.local_addr().unwrap();
        let expect = expect_agent();
        let first = {
            let server = std::sync::Arc::clone(&server);
            tokio::spawn(async move { server.serve_one(expect, Duration::from_secs(5)).await })
        };
        let viewer = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&viewer, addr, 1, &use_circuit(1, 2, 42), true).await;
        let mut buf = [0u8; 4096];
        let mut saw_handshake = false;
        let start = Instant::now();
        while !saw_handshake && start.elapsed() < Duration::from_secs(2) {
            if let Some(packet) = recv(&viewer, &mut buf, Duration::from_millis(200)).await
                && packet.id == RegionHandshake::ID
            {
                saw_handshake = true;
            }
        }
        assert!(saw_handshake);

        let other = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        send(&other, addr, 4, &use_circuit(1, 2, 42), true).await;
        let mut acked = false;
        let start = Instant::now();
        while !acked && start.elapsed() < Duration::from_secs(2) {
            if let Some(packet) = recv(&other, &mut buf, Duration::from_millis(200)).await
                && packet.id == PacketAck::ID
            {
                assert_eq!(packet.sequence, 0);
                assert!(!packet.reliable());
                acked = true;
            }
        }
        assert!(acked, "foreign UseCircuitCode was not acked");

        let mut ping = StartPingCheck::default();
        ping.ping_id.ping_id = 3;
        send(&viewer, addr, 2, &ping, false).await;
        let mut pong = false;
        let start = Instant::now();
        while !pong && start.elapsed() < Duration::from_secs(2) {
            if let Some(packet) = recv(&viewer, &mut buf, Duration::from_millis(200)).await
                && packet.id == CompletePingCheck::ID
            {
                pong = true;
            }
        }
        assert!(pong, "mapped viewer lost the circuit");

        let mut request = LogoutRequest::default();
        request.agent_data.agent_id = expect.agent_id;
        request.agent_data.session_id = expect.session_id;
        send(&viewer, addr, 3, &request, true).await;
        first.await.unwrap().unwrap();

        let second = {
            let server = std::sync::Arc::clone(&server);
            tokio::spawn(async move { server.serve_one(expect, Duration::from_secs(5)).await })
        };
        let mut handed = false;
        let start = Instant::now();
        while !handed && start.elapsed() < Duration::from_secs(2) {
            if let Some(packet) = recv(&other, &mut buf, Duration::from_millis(200)).await
                && packet.id == RegionHandshake::ID
            {
                handed = true;
            }
        }
        assert!(handed, "queued UseCircuitCode was not served");
        let mut request = LogoutRequest::default();
        request.agent_data.agent_id = expect.agent_id;
        request.agent_data.session_id = expect.session_id;
        send(&other, addr, 5, &request, true).await;
        second.await.unwrap().unwrap();
    }

    #[test]
    fn the_unacked_gauge_is_the_sum_of_open_circuits_and_clears_on_drop() {
        use std::sync::Arc;
        use std::sync::atomic::Ordering;

        use ferroan_protocol::reliability::Resend;

        use super::{Coding, Payload, State, UdpCounters};
        use crate::{ArrivalConfig, HandshakeConfig};

        let udp = Arc::new(UdpCounters::default());
        let mut first = State::new(
            HandshakeConfig::for_region(Uuid::nil()),
            ArrivalConfig::default(),
        );
        let mut second = State::new(
            HandshakeConfig::for_region(Uuid::nil()),
            ArrivalConfig::default(),
        );
        first.udp = Some(Arc::clone(&udp));
        second.udp = Some(Arc::clone(&udp));
        let now = std::time::Instant::now();
        let payload = Payload {
            bytes: vec![1],
            coding: Coding::Plain,
            reliable: true,
        };
        first
            .unacked
            .insert(1, payload.clone(), now, Resend::DEFAULT)
            .unwrap();
        first
            .unacked
            .insert(2, payload.clone(), now, Resend::DEFAULT)
            .unwrap();
        second
            .unacked
            .insert(3, payload, now, Resend::DEFAULT)
            .unwrap();
        first.publish_unacked();
        second.publish_unacked();
        assert_eq!(udp.unacked.load(Ordering::Relaxed), 3);
        first.unacked.acknowledge([1]);
        first.publish_unacked();
        assert_eq!(udp.unacked.load(Ordering::Relaxed), 2);
        drop(first);
        assert_eq!(udp.unacked.load(Ordering::Relaxed), 1);
        drop(second);
        assert_eq!(udp.unacked.load(Ordering::Relaxed), 0);
    }
}

#[cfg(test)]
mod image_seq_tests {
    use super::ImageSequences;

    #[test]
    fn an_image_sequence_must_increase_until_the_map_resets() {
        let mut seq = ImageSequences::default();
        assert!(seq.accept(1_000, 7, 5));
        assert!(!seq.accept(1_000, 7, 5));
        assert!(!seq.accept(1_000, 7, 4));
        assert!(seq.accept(1_000, 7, 6));
        assert!(seq.accept(1_000, 8, 1));
        assert!(seq.accept(20_000, 7, 7));
        assert!(!seq.accept(31_001, 7, 1));
        assert!(seq.accept(61_002, 7, 1));
    }

    #[test]
    fn a_new_image_local_id_past_the_cap_is_refused() {
        let mut seq = ImageSequences::default();
        for id in 0..super::MAX_IMAGE_SEQUENCES as u32 {
            assert!(seq.accept(1_000, id, 1));
        }
        assert!(!seq.accept(1_000, super::MAX_IMAGE_SEQUENCES as u32, 1));
        assert_eq!(seq.last.len(), super::MAX_IMAGE_SEQUENCES);
        assert!(seq.accept(1_000, 0, 2));
        assert!(seq.accept(31_001, 7, 1));
        assert_eq!(seq.last.len(), 1);
    }
}
