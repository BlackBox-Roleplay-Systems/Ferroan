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
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//     (CompleteMovement's SendInitialAvatarDataToAllAgents, appearance and
//      animation loop, SendOtherAgentsAvatarFullToMe, SendAnimPack,
//      HasMovedAway, MakeChildAgent's kills, SendKillTo)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs (RemoveClient's kill)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (SendEntityFullUpdateImmediate, CreateAvatarUpdateBlock's live values,
//      SendKillObject, SendTerminateFriend, SendChangeUserRights,
//      SendAgentOnline, SendAgentOffline)
//   KanikaBreed/OpenSim-Tranquillity @ c401bceecd1684832ae8ba86a31b5ee01a4ded7b
// Camera constraints also follow ScenePresence.cs 2640–2742 (checkCameraCollision,
// UpdateCameraCollisionPlane, RayCastCameraCallback) at Pin9
// 41f18f983bb2bfc82e033fed410d361ba57d5aa4.
// The four friendship variants also follow LLClientView.cs SendTerminateFriend
// 4167-4174, SendChangeUserRights 13438-13452, SendAgentOnline 3446-3462 and
// SendAgentOffline 3464-3478 at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! What one viewer is told about the other avatars, outside the entity
//! queue. C# writes these straight onto the viewer's task category:
//! `SendEntityFullUpdateImmediate`, `SendAppearance`, `SendAnimations` and
//! `SendKillObject`.
//! The frame decides when and to whom; the circuit writes the packets in
//! the order they were queued.
//!
//! - An arrival (`CompleteMovement`) sends the avatar's full update to every
//!   other attached viewer, then its appearance to each of them. Its own
//!   viewer gets both from its circuit. Its animations follow, on its own
//!   viewer and on each of the others (`SendAnimPackToAgent`,
//!   `SendAnimPackToAgentNF`).
//! - `SendInitialData` sends every other root avatar's full update,
//!   appearance and animations to the viewer that has just finished its wait.
//! - A root's animation pack (`SendAnimPack`) goes to every viewer, its own
//!   and children included, whenever its animator owes one.
//! - A root that leaves the region (`RemoveClient`) is killed on every other
//!   viewer. A hop away kills it on every root viewer that has no child in
//!   the destination (`MakeChildAgent`), and a hop out of view range kills
//!   it, and every other root on it, both ways first (`HasMovedAway(false)`).
//!
//! - Every 50th frame each viewer whose circuit is open gets the minimap
//!   dots ([`crate::coarse`]), behind whatever is already waiting.
//!
//! A presence wears its groups in an attachment list — the analogue of
//! `ScenePresence.m_attachments` (`ScenePresence.cs` 300) behind its
//! `AttachmentsSyncLock` (302) — which P2.13c's attach path writes and P2.13b's
//! `GetAttachmentsReport` (`AttachmentsModule.cs` 223, reading the list at 231)
//! reads, beside the pin's own three: `LLClientView.cs` 5126, which drops an
//! update for a group the presence does not list, `BunchOfCaps.cs` 1590, and
//! `CameraOnlyModeModule.cs` 141 (Q571a). The group-side half the readers query
//! is `SceneObjectGroup.IsAttachment` (`SceneObjectGroup.cs` 319–331), and the
//! point it carries is the root's one-byte `Shape.State` (445–458). The
//! module's config section, disable gate and console commands are P2.13b, the
//! attach path P2.13c and the packet compare P2.13g.
//!
//! An avatar is hidden by parcel through `ParcelHideThisAvatar`, which
//! `Scene::hides_from` in `frame.rs` already implements: the hide bit stored
//! with the subject's parcel, a differing viewer parcel, and the receiver's own
//! god exception.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use ferroan_diag::{
    Action, Hit, Kind, REGION_AVATAR_PACKETS, REGION_AVATAR_PRESERVED, hit, refuse,
};
use ferroan_protocol::msgs::{
    ChangeUserRights, OfflineNotification, OnlineNotification, TerminateFriendship,
    change_user_rights, offline_notification, online_notification, terminate_friendship,
};
use uuid::Uuid;

use crate::animation::Anim;
use crate::coarse::CoarseLocations;

/// Waiting avatar packets per viewer. C# writes them to the outbox with no
/// bound; Ferroan refuses the next one past this (`region.avatar-packets`).
/// The circuit takes them only while its reliable window has room, so a
/// viewer that stops acknowledging leaves them here.
///
/// The figure counts all three of [`PacketCategory`]'s queues together: the
/// split is the pin's service order and not three bounds of three times this.
///
/// It counts what the three queues hold and not what a viewer's feed additionally
/// owes: a friendship door that finds no room builds nothing and leaves the
/// record **standing** ([`AvatarPackets::push_owed`]), and a record holds no
/// packets, so the figure every door that adds one is measured against
/// ([`AvatarPackets::fits`]) is the queues' own and a viewer holds no packet past
/// it. Q972's review measured the other shape — the refused batch retained as
/// packets and counted beside the queues — under which a viewer whose circuit
/// never drained owed 4,097 out of a bound of 4,096.
pub const MAX_AVATAR_PACKETS: usize = 4096;

/// The records one viewer's feed holds, at most one per other agent
/// ([`AvatarPackets::push_owed`], `region.avatar-preserved`).
///
/// A record is state and not packets, so this bounds the records and not the
/// queues beside them, and the figure is `friends.rows`'s own: one `Friends`
/// read answers at most 4,096 rows, so a viewer's own list cannot hold more
/// counterparties than this and the cap never refuses a record for a friend the
/// viewer has. What it bounds is the circuit that never drains again, which is
/// the one case a record stands for the life of the feed
/// ([docs/limits/region.avatar-preserved.md](../../../docs/limits/region.avatar-preserved.md)).
pub(crate) const MAX_OWED_AGENTS: usize = 4096;

/// The throttle category one waiting avatar packet is written on, named in
/// [`Self::ALL`] in the order `DequeueOutgoing` inspects the categories.
///
/// The pin keeps one outbox per category and services them independently:
/// `LLUDPClient.DequeueOutgoing` (528-540) inspects the categories in ascending
/// number — "queues with a lower `ThrottleOutPacketType` number will see their
/// packet get sent first" — and sends from the first that holds a packet and
/// room for it, so a full asset outbox never stops a task packet from leaving
/// and the only stall the three share is the `NeedAcks.Count() > 50` gate
/// (611). Ferroan's viewer feed kept **one** queue for all three until Q939,
/// and the circuit could not take a task packet without first taking whatever
/// the queue held in front of it: a 180,000-byte answer filled the asset
/// bucket's 256 slots, the next chunk went to the circuit's single hold, and
/// the hold stopped the whole feed, so a health update behind the chunks never
/// left although the task outbox had credit and nothing was unacknowledged
/// (`docs/found/Q939.md`). One queue per category is the pin's own shape, and
/// it is what lets the circuit ask for the category it is ready to serve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PacketCategory {
    /// `pending_task`, on the TASK category (4): everything the pin writes with
    /// `OutPacket` and no category of its own, and the eight packets whose own
    /// pin category is `Asset` and whose deviation to task is recorded beside
    /// [`AvatarPacket::CreateUpdate`].
    Task,
    /// `pending_land`, on the LAND category (5): the dwell reply.
    Land,
    /// `pending_asset`, on the ASSET category (6): a transfer answer's header,
    /// its chunks and `SendAssetNotFound` (`LLClientView.cs` 3758, 3769, 3802
    /// and 3820).
    Asset,
}

impl PacketCategory {
    /// The three categories in the order the pin inspects them, which is the
    /// order the circuit asks for them.
    pub const ALL: [Self; 3] = [Self::Task, Self::Land, Self::Asset];

    /// Which slot of a three-long table this is, in [`Self::ALL`]'s order.
    pub fn slot(self) -> usize {
        match self {
            Self::Task => 0,
            Self::Land => 1,
            Self::Asset => 2,
        }
    }

    /// The category the pin writes one packet on.
    ///
    /// The dwell reply goes on land (`OutPacket(pd, ThrottleOutPacketType.Land)`,
    /// `LLClientView.cs` 4437-4450), a transfer answer's header and its chunks
    /// on asset (3758, 3769, 3802 and 3820) and a wearable's upload answer on
    /// asset too (6044, Q931); everything else, the eight `Asset`-category
    /// packets Ferroan carries on the task outbox among them, goes on task. The
    /// circuit classifies the packet a second time when it picks the outbox it
    /// joins, and the two readings are the same four arms over the same four pin
    /// lines.
    pub fn of(packet: &AvatarPacket) -> Self {
        match packet {
            AvatarPacket::ParcelDwellReply(_) => Self::Land,
            AvatarPacket::TransferInfo(_) | AvatarPacket::TransferPacket(_) => Self::Asset,
            // Q931: `SendAssetUploadCompleteMessage` (6044) writes the upload's
            // answer on the `Asset` category, so this packet follows the pin and
            // does not join the eight deviations recorded above.
            AvatarPacket::AssetUploadComplete(_) => Self::Asset,
            _ => Self::Task,
        }
    }
}

/// What `CreateAvatarUpdateBlock` and `SendAppearance` read that the frame
/// does not own: the name, the group title and the stored appearance.
#[derive(Clone, Debug, PartialEq)]
pub struct AvatarLook {
    pub first_name: String,
    pub last_name: String,
    /// `ScenePresence.Grouptitle`. Empty when no groups module set a title.
    pub title: String,
    pub visual_params: Vec<u8>,
    /// `TextureEntry.GetBakesBytes`.
    pub texture: Vec<u8>,
    /// `AvatarAppearance.AvatarHeight`, the Z of `AvatarSize`.
    pub height: f32,
    /// `AvatarPreferencesHoverZ`.
    pub hover: f32,
}

/// One avatar as `CreateAvatarUpdateBlock` reads it when the packet is
/// built: the live presence values at that moment.
#[derive(Clone, Debug, PartialEq)]
pub struct AvatarFull {
    pub agent: Uuid,
    pub local_id: u32,
    pub look: Arc<AvatarLook>,
    pub collision_plane: [f32; 4],
    /// `OffsetPosition`: the region position of an avatar that does not sit,
    /// and the group-relative seat offset (`m_pos`) of one that does.
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    /// `Rotation`, with X and Y already zeroed when the avatar neither flies
    /// nor sits on an object.
    pub rotation: [f32; 4],
    /// `ParentID`: the linkset root's local id when the avatar sits on a prim,
    /// else 0 (`CreateAvatarUpdateBlock` 7537-7541).
    /// `ParentPart.ParentGroup.LocalId`, the seat group's root local id
    /// (`LLClientView.cs` 7537–7541, `SceneObjectGroup.cs` 2026–2029: the
    /// group's local id is its root's), and zero when the avatar does not sit
    /// (`AddZeros(4)`). It is the local id of the part the avatar sits on's
    /// group root, not of the part itself: a child sit names the root.
    pub parent: u32,
}

/// One packet for one viewer, in queue order.
#[derive(Clone, Debug, PartialEq)]
pub enum AvatarPacket {
    /// `SendEntityFullUpdateImmediate` of an avatar.
    Full(AvatarFull),
    /// `SendAppearanceToAgentNF` with cofVersion -1.
    Appearance { agent: Uuid, look: Arc<AvatarLook> },
    /// `SendAnimations`: `agent`'s set as `GetArrays` reads it when queued,
    /// the default first. The circuit builds the blocks for its viewer.
    Animations { agent: Uuid, animations: Vec<Anim> },
    /// `SendKillObject`.
    Kill(Vec<u32>),
    /// The controlling viewer’s camera collision plane.
    CameraConstraint([f32; 4]),
    /// `SendCoarseLocationUpdate`.
    Coarse(CoarseLocations),
    /// `SendAlertMessage`. The text is the dialog body.
    Alert(String),
    /// `SendAgentAlertMessage` to the receiving viewer (P3.61, Q181): the
    /// dialog body the region task carries. `LLClientView.SendAgentAlertMessage`
    /// (`LLClientView.cs` 3232–3243) stamps the viewer's own agent id and
    /// prepends the "/" when the circuit builds the packet.
    AgentAlert(String),
    /// `SendAgentAlertMessage` with the pin's own modal flag (Q712): the two
    /// money-path alerts of `ClientParcelBuyPass`
    /// (`LandManagementModule.cs` 644, 652) pass `true`, and a modal message
    /// keeps its text without the "/" the circuit's non-modal rule prepends.
    /// The flag rides with the text to the circuit, which builds the packet
    /// the same way [`AgentAlert`] does.
    AgentAlertModal(String, bool),
    /// `RestartModule.DoOneNotice`'s restart countdown (Q726): the
    /// `SendAlertMessage(message, info, extra)` (`LLClientView.cs` 3210–3223)
    /// the pin posts to every root client before each rung
    /// (`RestartModule.cs` 203–217). The region name and the seconds to the
    /// next rung ride to the circuit, which builds the `AlertMessage` carrying
    /// its one filled `AlertInfo` block — unlike [`Alert`], whose `AlertInfo`
    /// the pin leaves empty.
    RestartNotice { sim_name: String, seconds: i32 },
    /// `SendSimStats`: the reporter's packet, sequence still 0.
    SimStats(Box<ferroan_protocol::msgs::SimStats>),
    /// `SendInventoryItemCreateUpdate` (Q213): one copied item's reply, built
    /// for the resolved recipient. C# writes it on the `Asset` throttle
    /// category; Ferroan's circuit carries it with the other avatar packets
    /// on the task outbox (docs/found/Q213.md).
    CreateUpdate(Box<ferroan_protocol::msgs::UpdateCreateInventoryItem>),
    /// `SendBulkUpdateInventory`'s folder packet (Q683): one packet of the
    /// walk `LLClientView.SendBulkUpdateInventoryFolder` runs over a folder
    /// `load iar` placed, for a logged-in owner. C# writes it on the
    /// `Asset` throttle category; Ferroan's circuit carries it with the
    /// other avatar packets on the task outbox, the Q213 deviation
    /// (docs/found/Q683.md).
    BulkUpdate(Box<ferroan_protocol::msgs::BulkUpdateInventory>),
    /// `SendEconomyData` (Q614): the money module's answer to an
    /// `EconomyDataRequest`. `LLClientView.SendEconomyData` sets the reliable
    /// flag and writes it on the task category (3062–3088).
    EconomyData(ferroan_protocol::msgs::EconomyData),
    /// `SendMoneyBalance` (Q614): the money module's balance reply, written
    /// on the task category (`LLClientView.cs` 2320–2338).
    MoneyBalanceReply(ferroan_protocol::msgs::MoneyBalanceReply),
    /// `SendInstantMessage` (Q625): the rewritten offer a recipient in the
    /// region is sent once the copy is in their inventory
    /// (`InventoryTransferModule.cs` 250-257). The packet is built for the
    /// resolved recipient. C# writes it on the `Unknown` throttle category
    /// (`m_udpServer.SendUDPPacket(m_udpClient, buf, ThrottleOutPacketType.Unknown)`,
    /// `LLClientView.cs` 1255); Ferroan's circuit models the LAND, RESEND,
    /// WIND, TASK and ASSET categories and carries this `Unknown` packet with
    /// the other avatar packets on the task outbox, as it does `CreateUpdate`
    /// above whose pin category is `Asset`.
    InstantMessage(Box<ferroan_protocol::msgs::ImprovedInstantMessage>),
    /// `LLClientView.SendAvatarProperties` (3380-3397), for a viewer who was
    /// waiting on an avatar another viewer asked about
    /// (`UserProfileModule.cs` 200-215's `foreach (IClientAPI cli in clients)`).
    /// The packet is built for the resolved recipient — its `AgentData.AgentID`
    /// is that viewer's own id and its `AgentData.AvatarID` the asked-about one —
    /// because the region builds it and the circuit only frames it. Written on
    /// the task category (`OutPacket(avatarReply, ThrottleOutPacketType.Task)`,
    /// 3396), as the circuit does for every packet on its task outbox.
    ///
    /// Q921, and the reason it is on the feed at all rather than on the circuit
    /// that posted the (169): the pin's `SendAvatarProperties` takes an
    /// `IClientAPI`, and a region that answers a waiting client on another
    /// viewer's circuit has no handle on that circuit. The asker's own two come
    /// back on the bridge channel; these are the others'.
    AvatarPropertiesReply(Box<ferroan_protocol::msgs::AvatarPropertiesReply>),
    /// `LLClientView.SendAvatarInterestsReply` (13422-13436), the (172) beside
    /// [`AvatarPacket::AvatarPropertiesReply`] and for the same reason, on the
    /// same task category (13435). The two are sent in the pin's order — 186-189,
    /// 205-207 and 211-213 — and one request carries both so the feed keeps that
    /// order.
    AvatarInterestsReply(Box<ferroan_protocol::msgs::AvatarInterestsReply>),
    /// `SendPayPrice` (Q615): the money module's pay price reply, written
    /// on the task category (`LLClientView.cs` 2339–2371). The packet class
    /// defaults the reliable flag on and the template leaves it unencoded,
    /// so the circuit writes it reliable and not zero-coded.
    PayPriceReply(ferroan_protocol::msgs::PayPriceReply),
    /// `SendRegionInfoToEstateMenu` (Q616a): the region's live estate and
    /// region-settings state for one client, built by
    /// [`crate::region_info::RegionInfoModel::packet`]. C# writes it with
    /// `OutPacket` on the `Task` category (`LLClientView.cs` 6676), so the
    /// circuit carries it reliable and zero-coded like the other task
    /// packets.
    RegionInfo(Box<ferroan_protocol::msgs::RegionInfo>),
    /// `SendEstateCovenantInformation` (Q724): the `EstateCovenantReply` (204)
    /// the (203) `EstateCovenantRequest` answers, built by
    /// [`crate::region_info::RegionInfoModel::estate_covenant_reply`] from the
    /// live model. C# writes it with `OutPacket` on the `Task` category
    /// (`LLClientView.cs` 6688), like the `RegionInfo` above; the template
    /// marks it `Unencoded`, so the circuit carries it reliable and plain.
    EstateCovenantReply(Box<ferroan_protocol::msgs::EstateCovenantReply>),
    /// `SendTelehubInfo` (Q743): the `TelehubInfo` (Low 10) the telehub
    /// floater's (260) command answers, built by
    /// [`crate::frame`] from the installed `RegionSettings.TelehubObject`, its
    /// spawn points and the group's own name, position and rotation
    /// (`EstateManagementModule.cs` 2413–2443 over `LLClientView.cs`
    /// 6727–6742). C# writes it with `OutPacket` on the `Task` category
    /// (`LLClientView.cs` 6741), like `EstateCovenantReply` above, so the
    /// circuit carries it reliable and plain. It carries no `AgentData`, so
    /// there is no session for the circuit to stamp either.
    TelehubInfo(Box<ferroan_protocol::msgs::TelehubInfo>),
    /// `SendScriptRunningReply` (Q846): the answer to the (243)
    /// `GetScriptRunning`, and the only form the pin sends when the region
    /// holds no `IEventQueue` (`LLClientView.cs` 3694–3717 at Pin10). It
    /// carries no `AgentData`, so there is no session for the circuit to
    /// stamp; the template marks Low 244 `Unencoded` and the pin's capture of
    /// it carries flag byte 64, `PacketFlags::RELIABLE` with `ZEROCODED` off,
    /// so the circuit carries it reliable and plain like `EstateCovenantReply`
    /// above.
    ScriptRunningReply(Box<ferroan_protocol::msgs::ScriptRunningReply>),
    /// `SendEstateList` (Q617): one chunk of the estate access list reply —
    /// the `setaccess` method of the estate owner message — built by
    /// [`crate::estate::estate_list_packets`]. C# writes it with `OutPacket`
    /// on the `Task` category (`LLClientView.cs` 6562–6563), so the circuit
    /// carries it reliable and, as the template marks 260, zero-coded. The
    /// frame builds the packet and leaves `AgentData.SessionID` nil; this
    /// side stamps the circuit's own session, which is what `SessionId` is.
    EstateAccessList(Box<ferroan_protocol::msgs::EstateOwnerMessage>),
    /// `SendEstateExperiences` (Q720): the whole `setexperience` reply — the
    /// estate's allowed, trusted (key) and blocked Experience lists in one
    /// packet — built by [`crate::estate::estate_experience_packets`]. C# writes
    /// it with `OutPacket` on the `Task` category (`LLClientView.cs`
    /// 6617–6618) and sets `Header.Reliable`, so the circuit carries it
    /// reliable and, as the template marks 260, zero-coded. Unlike
    /// `EstateAccessList` above it is never chunked: the pin allocates the
    /// `5 + numberIDs` blocks and sends them in one packet (6580–6587). The
    /// frame builds the packet and leaves `AgentData.SessionID` nil; this side
    /// stamps the circuit's own session.
    EstateExperienceList(Box<ferroan_protocol::msgs::EstateOwnerMessage>),
    /// `SendRegionHandshake` (Q621): the region handshake the estate terrain
    /// write resends, built by the region's installed
    /// [`crate::terrain_handshake::HandshakeBuilder`] for this viewer and
    /// carrying that viewer's post-write terrain. C# writes it
    /// with `SendUDPPacket` on the `Unknown` category
    /// (`LLClientView.cs` 1049), a category Ferroan's circuit does not model,
    /// so the circuit carries it on the task outbox as it does `CreateUpdate`
    /// and `BulkUpdate` above (docs/found/Q213.md, docs/found/Q683.md). The
    /// packet's own coding is the template's: reliable and zero-coded, the same
    /// bytes the login send writes.
    RegionHandshake(Box<ferroan_protocol::msgs::RegionHandshake>),
    /// `SendHealth` (Q572): the health the heal tick, `setHealthWithUpdate` and
    /// the damage door hand the presence's own viewer, as a `HealthMessage` on
    /// the task throttle (`LLClientView.cs` 3439–3445).
    Health(f32),
    /// `SendSitResponse` (Q198a): the sit response the frame builds for a
    /// viewer that asked to sit on a prim. `LLClientView.SendSitResponse`
    /// (3498–3512) writes it on the task throttle.
    SitResponse(ferroan_protocol::msgs::AvatarSitResponse),
    /// `SendBlueBoxMessage` (Q711): the money module's buy refusal, the
    /// message text from `UUID.Zero` and the empty name
    /// (`SampleMoneyModule.cs` 805, 811). The frame gates it on the buyer not
    /// being a child (3408); the region's mapping builds the instant message
    /// (`LLClientView.SendInstantMessage` 1167–1256), which the pin hand-builds
    /// without spec zero coding (1160–1165), and the circuit sends plain.
    BlueBox(String),
    /// `SendInventoryUpdate`'s `InventoryDescendents` packets (Q711): the buy
    /// worker builds them from the folder read-back after a copy or a contents
    /// move, and the frame delivers them to the buyer. C# writes them on the
    /// `Asset` throttle category without automatic splitting
    /// (`LLClientView.cs` 2432–2495); Ferroan's circuit carries them with the
    /// other avatar packets on the task outbox, as the create-update reply
    /// does (docs/found/Q213.md).
    Descendents(Box<ferroan_protocol::msgs::InventoryDescendents>),
    /// `SendParcelOverlay` (Q647): one 4 m-cell chunk of the region's parcel
    /// map, built for this recipient (`LandManagementModule.SendParcelOverlay`
    /// 1429+). The C# category is land, not avatar; this rides the avatar
    /// feed the way `CreateUpdate` rides the asset one, because a post-edit
    /// re-send has no other route to a seated viewer and the arrival path
    /// only ever sends the circuit's staged copy.
    ParcelOverlay {
        sequence_id: i32,
        data: Box<[u8; 1024]>,
    },
    /// `SendParcelDwellReply` (Q654): the dwell answer to one viewer's
    /// `ParcelDwellRequest`, built for the recipient with its own agent id
    /// (`DwellModule.cs` 97-106, `LLClientView.cs` 4437-4450). C# writes it
    /// on the land category; the circuit encodes it from the land bucket.
    ParcelDwellReply(ferroan_protocol::msgs::ParcelDwellReply),
    /// `SendParcelInfo` (Q701b): the `ParcelInfoReply` the
    /// `ParcelInfoRequest` handler answers with, built by
    /// [`crate::parcels::info::reply_packet`] from the 30-second cache or a
    /// fresh lookup (`LandManagementModule.cs` 2296-2373,
    /// `LLClientView.cs` 3836-3868). The C# category is land, not avatar;
    /// this rides the avatar feed the way `ParcelOverlay` does, reliable and
    /// zero-coded as the template marks packet 55.
    ParcelInfoReply(Box<ferroan_protocol::msgs::ParcelInfoReply>),
    /// `SendForceClientSelectObjects` (Q705): one chunk of the local ids a
    /// parcel selection forces onto this viewer
    /// (`LLClientView.cs` 6920-6962). `reset_list` is the packet's
    /// `Header.ResetList`, set on the first chunk of a selection and clear on
    /// the rest. The frame chunks at `MAX_OBJECTS_PER_PACKET` (251) and sends
    /// nothing for an empty selection, as the pin's loop does. C# writes it on
    /// the task category with `Header.Zerocoded` set (6959) and never clears
    /// the reliable bit the constructed header carries, so it leaves reliable;
    /// the circuit zero codes it the way the terse update does and `build_raw`
    /// clears the flag when coding does not help, as `SendPacketData` does.
    ForceObjectSelect {
        reset_list: bool,
        local_ids: Vec<u32>,
    },
    /// `LLClientView.SendTriggeredSound` (3327–3339): one viewer's
    /// `SoundTrigger`. `SoundModule.TriggerSound` and
    /// `TriggerSoundLimited` send one per root presence they serve.
    TriggeredSound(TriggeredSound),
    /// `SendXferPacket` (Q735): one chunk of an Xfer download the frame's
    /// [`crate::xfer::XferModule`] produced — the request, the ack that
    /// advances the walk or the resend tick each yield the packets the pin
    /// would put on the wire (`XferModule.cs` 424). C# hand-builds the
    /// datagram with the reliable flag clear — "Xfer control must provide
    /// reliabialty" (`LLClientView.cs` 2991–2996) — and writes it on the
    /// task category (3037); the circuit carries it with the other avatar
    /// packets, plain and not reliable, as it does `SimStats`.
    Xfer(crate::xfer::XferChunk),
    /// `InitiateDownload` (Q737, P5.18e): the terrain download's opening
    /// packet, built by the frame for the one viewer who asked.
    /// `HandleTerrainRequest` (`EstateManagementModule.cs` 1858-1891) saves
    /// the region's terrain to an in-memory `terrain.raw`, registers it with
    /// the Xfer manager under a fresh name and calls `SendInitiateDownload`
    /// (`LLClientView.cs` 6068-6075), which carries the requesting agent in
    /// `AgentData.AgentID`, the Xfer file's name in `FileData.SimFilename`
    /// and the viewer's own file name in `FileData.ViewerFilename`. C# writes
    /// it with `OutPacket` on the `Asset` category, reliable and not
    /// zero-coded (the template marks 403 `Unencoded` and the packet class
    /// sets no header field); the pin's category is the one the circuit models
    /// for the transfer family alone, so the task outbox carries it as it
    /// carries `CreateUpdate` (Q213, Q683). The viewer reads the Xfer name from
    /// it and asks for the file with a `RequestXfer`, whose chunks ride this
    /// same feed as [`AvatarPacket::Xfer`].
    InitiateDownload(Box<ferroan_protocol::msgs::InitiateDownload>),
    /// `SendXferRequest` (Q738, P5.18g): the terrain upload's opening ask,
    /// built by [`crate::xfer_upload::XferUpload::request_start_xfer`] for the
    /// one viewer who asked to upload. `EstateTerrainXferHandler`
    /// (`EstateTerrainXferHandler.cs` 78-82) takes the next xfer id from
    /// `Util.GetNextXferID` and `SendXferRequest` (`LLClientView.cs`
    /// 6047-6057) writes the five fields it was given, then sets
    /// `Header.Zerocoded = true` (6055) and writes the packet on the `Asset`
    /// category. The template already marks 156 `Zerocoded`, so the header the
    /// pin forces is the circuit's default coding; the pin's `Asset` category is
    /// the one the circuit models for the transfer family alone, so the task
    /// outbox carries it as it carries [`AvatarPacket::InitiateDownload`]. The
    /// viewer answers the ask by
    /// sending `SendXferPacket` datagrams, whose route to the upload is the
    /// region's.
    RequestXfer(ferroan_protocol::msgs::RequestXfer),
    /// `SendConfirmXfer` (Q738, P5.18g): the ack one uploaded `SendXferPacket`
    /// earned. `XferReceive` sends it for the packet taken (103, the
    /// re-confirm of a done upload) and for the packet appended (129), through
    /// `SendConfirmXfer` (`LLClientView.cs` 6059-6066), which sets
    /// `Header.Zerocoded = true` (6064) and writes on the `Asset` category. The
    /// template marks 19 `Unencoded`, so unlike [`AvatarPacket::RequestXfer`]
    /// the pin's own header field is what makes this zero-coded and the circuit
    /// follows it rather than the template.
    XferConfirm(ferroan_protocol::msgs::ConfirmXferPacket),
    /// `SendAbortXferPacket` (Q738, P5.18g): the abort one refused upload
    /// ended it with (`EstateTerrainXferHandler.cs` 144). The pin does not send
    /// a packet here: it hand-builds 22 bytes (`LLClientView.cs` 3040-3060),
    /// the ten-byte header carrying `Helpers.MSG_RELIABLE` and nothing else,
    /// then the id at 10 and the reason 0 at 18, and writes them on the `Asset`
    /// category. The generated `AbortXfer` is those same 22 bytes — a 10-byte
    /// header, `XferID.ID` and `XferID.Result` — plain and reliable, which is
    /// what [`ferroan_protocol`]'s coding of template 157 gives, so the circuit
    /// encodes it as it stands.
    XferAbort(ferroan_protocol::msgs::AbortXfer),
    /// `SendLandAccessListData` (Q651): one `ParcelAccessListReply` of the
    /// parcel access and ban lists, built by the frame for the requesting
    /// viewer (`LandObject.SendAccessList` 1075-1113,
    /// `LLClientView.SendLandAccessListData` 6895-6920). C# writes it on the
    /// task category, reliable and zero-coded (`OutPacket`, 6917); the packet
    /// class defaults the reliable flag and the template marks 216 zerocoded,
    /// which is what the circuit's default encoding gives.
    AccessListReply(Box<ferroan_protocol::msgs::ParcelAccessListReply>),
    /// `LLClientView.SendAttachedSoundGainChange` (3341–3348): one viewer's
    /// attached-sound volume. `SceneObjectPart.AdjustSoundGain`
    /// (`SceneObjectPart.cs` 2209–2220) sends one to every root client.
    AttachedSoundGainChange(AttachedSoundGainChange),
    /// `LLClientView.SendPlayAttachedSound` (3306–3318): one viewer's
    /// `AttachedSound`. `SoundModule.PlayAttachedSound` (`SoundModule.cs`
    /// 147–148 and 158–159) sends one to every root presence it serves —
    /// the wearer alone at a private attachment point, and nobody at all
    /// while Ferroan carries no wearer to look up.
    AttachedSound(AttachedSound),
    /// `LLClientView.SendPreLoadSound` (3291–3304): one viewer's
    /// `PreloadSound`. `SoundModule.PreloadSound` (291 and 311) sends one to
    /// every root presence inside twice the part's radius. The sender sets
    /// `Header.Zerocoded` (3302), the one header field of the four sound
    /// senders that touches one; the send path keeps the zero coding only
    /// when it is not longer (`LLUDPServer.cs` 774–792), which is what the
    /// circuit's zero-coding request reproduces.
    PreloadSound(PreloadSound),
    /// `ClientSendDetailedEstateData` (Q715): one packet of the estate
    /// floater's reply — the `estateupdateinfo` packet or one `setaccess`
    /// list — built by [`crate::estate_floater::estate_floater`] for the one
    /// client that opened the floater. C# writes both through
    /// `LLClientView.OutPacket` on the `Task` category (`LLClientView.cs`
    /// 6563 and 6724), so this rides the task outbox reliable and zero-coded
    /// as the template marks 260. On the `setaccess` packets the frame stamps
    /// `AgentID` and `TransactionID` and leaves `SessionID` nil; the
    /// `estateupdateinfo` packet leaves both ids nil (6698-6701), so the
    /// circuit stamps a session into neither.
    EstateOwnerMessage(Box<ferroan_protocol::msgs::EstateOwnerMessage>),
    /// `LLClientView.SendParcelMediaUpdate` (Q661, 13081-13097): one viewer's
    /// `ParcelMediaUpdate` (420), built by
    /// [`crate::parcel_media::parcel_media_update`] from the eight fields the
    /// parcel's media change carries. `LandManagementModule`'s cap path does
    /// not send this; the script rows do (P4.G10.5, Q491). C# writes it with
    /// `OutPacket` on the `Task` category (13096), and the template marks 420
    /// `Unencoded` (`message_template.msg` 8991), so the circuit carries it
    /// reliable and plain as the pin's own packet class does — the recording
    /// in `fixtures/parcel-media` shows the `0x40` reliable flag and no zero
    /// coding.
    ParcelMediaUpdate(Box<ferroan_protocol::msgs::ParcelMediaUpdate>),
    /// `LLClientView.SendParcelMediaCommand` (Q661, 13071-13079): one viewer's
    /// `ParcelMediaCommandMessage` (419), the flags, the command and the time
    /// a play, pause, stop or seek carries. Built by
    /// [`crate::parcel_media::parcel_media_command`]. The same `Task` category
    /// (13078) and the same `Unencoded` marking (8978) as the update above.
    ParcelMediaCommandMessage(Box<ferroan_protocol::msgs::ParcelMediaCommandMessage>),
    /// `LLClientView.SendTakeControls` (Q475, 2948-2964): one viewer's
    /// `ScriptControlChange` (189), the controls word a script took and the
    /// two flags the pin's three sends per registration and two per
    /// unregistration carry (`ScenePresence.cs` 6461-6462, 6510, 6662-6663).
    /// C# writes it with `OutPacket` on the `Task` category and the template
    /// marks 189 `Unencoded`, so the circuit carries it reliable and plain,
    /// as the pin's own packet class does.
    ScriptControlChange(Box<ferroan_protocol::msgs::ScriptControlChange>),
    /// `LLClientView.SendScriptQuestion` (Q809, 12481-12499): one viewer's
    /// `ScriptQuestion` (188), the permission question a running script's
    /// `llRequestPermissions` puts to the granter — the task and item ids, the
    /// root part's name and owner, the requested mask and the script's
    /// experience id (`LSLSystemAPI.cs` 3401-3403 at Pin10). Built by the
    /// frame's `send_script_question` (Q809's child module
    /// `frame/scene_permissions.rs`). The pin writes it with
    /// `OutPacket` on the `Task` category (12498) and the template marks 188
    /// `Unencoded` (`message_template.msg` 4245), so the circuit carries it
    /// reliable and plain. Like `ScriptControlChange` it carries no
    /// `AgentData`, so there is no session for the circuit to stamp; its
    /// `Experience` block is a separate group in the template and the encoder
    /// writes it always, which is what
    /// `fixtures/oracle/packet/ScriptQuestion.bin` measures: 70 bytes, 10 of
    /// header and 60 of body, and the body's last 16 are the block carrying
    /// the same synthetic id every other UUID field of the fixture carries.
    ScriptQuestion(Box<ferroan_protocol::msgs::ScriptQuestion>),
    /// `SendRemoveInventoryItem` (270, Q571d): the worn item leaves the
    /// viewer's inventory with the object a ground detach rezzed
    /// (`AttachmentsModule.cs` 892 at Pin10 `7dbaf74dd6`). The frame builds
    /// the message and leaves `AgentData.SessionID` nil; the circuit stamps
    /// the viewer's own session, as it does `RegionInfo` and
    /// `EstateAccessList`. The pin's sender sets `Header.Zerocoded`
    /// (`LLClientView.cs`'s `SendRemoveInventoryItem`) on a packet class
    /// whose constructor leaves it off, and writes it on the `Asset`
    /// category, which the circuit models for the transfer family alone — the
    /// task outbox carries it as it carries `CreateUpdate` and `BulkUpdate`
    /// (Q213, Q683).
    RemoveInventoryItem(Box<ferroan_protocol::msgs::RemoveInventoryItem>),
    /// `SendClearFollowCamProperties` (160): the scripted camera parameters an
    /// object set are cleared, and two rows send it. Q571d's ground detach
    /// clears them through `AttachmentsModule.ClearScriptedCamera`
    /// (911–914), which does
    /// `sp.ControllingClient?.SendClearFollowCamProperties(so.UUID)` — the
    /// group's uuid, the id `llSetCameraParams` sent, and an absent client
    /// sends nothing. Q480c's `llClearCameraParams` sends the same packet to
    /// the granting viewer on a granted call (`LSLSystemAPI.cs` 3678 at
    /// Pin10). The pin writes it on the `Task` category and the template marks
    /// 160 `Trusted Unencoded`, and the packet class sets no header field, so
    /// the circuit's reliable and plain defaults are the wire's. The packet
    /// carries no `AgentData`, so there is no session to stamp.
    ClearFollowCamProperties(Box<ferroan_protocol::msgs::ClearFollowCamProperties>),
    /// `LLClientView.SendGenericMessage` (Q569d, 1335-1408): one viewer's
    /// `GenericMessage` (261) — the light-share push's `Windlight` and
    /// `WindlightReset` ride it (`EnvironmentModule.SendLightShare`
    /// 908-914). The pin hand-writes the packet: the header is the static
    /// `GenericMessageHeader` (1258-1263, `MSG_RELIABLE` only — "not doing
    /// spec zeroencode on this"), the agent and session ids are the client's
    /// own (1344-1345), the transaction id is `UUID.Zero` (1346), the method
    /// and every parameter carry a one-byte length and a parameter past 255
    /// bytes is cut to it (1377-1378), and an empty list writes a zero
    /// count byte (1359-1366). The generated message's body is the pin's
    /// layout and its `var1` writer cuts at 255 the same way; the circuit
    /// stamps the viewer's own agent and session and forces plain coding, as
    /// the `InstantMessage` and `BlueBox` arms do for the pin's hand-built
    /// packets. The pin's throttle category is `Task`, which this circuit
    /// models, so nothing deviates; the `MAXPAYLOAD` split at 1380-1393 is
    /// unreachable for the light-share block's single 249-byte parameter.
    GenericMessage(Box<ferroan_protocol::msgs::GenericMessage>),
    /// `SendLandObjectOwners` (Q655): the parcel's object owners for the one
    /// viewer the permission check admitted, built by
    /// [`crate::parcels::object_owner_reply`]. `LLClientView.SendLandObjectOwners`
    /// (`LLClientView.cs` 6975–7007) sets `Header.Zerocoded` and writes the
    /// packet with `OutPacket` on the task category (7006), so the circuit
    /// encodes it reliable and zero-coded as the template marks 57.
    ParcelObjectOwners(ferroan_protocol::msgs::ParcelObjectOwnersReply),
    /// `LLClientView.SendSetFollowCamProperties` (Q480c, 13103-13121): one
    /// viewer's `SetFollowCamProperties` (159), the object's root UUID and
    /// the camera parameter pairs a granted `llSetCameraParams` built
    /// (`LSLSystemAPI.cs` 3666). C# writes it with `OutPacket` on the
    /// `Task` category (13120) and the template marks 159 `Trusted
    /// Unencoded` (`message_template.msg` 3632), so the circuit carries it
    /// reliable and plain, as the pin's own packet class does. The packet
    /// carries no `AgentData`, so there is no session to stamp. Its clearer,
    /// 160, is [`AvatarPacket::ClearFollowCamProperties`] further up: Q480c's
    /// `llClearCameraParams` and Q571d's ground detach both send it, and it
    /// keeps the position Q571d gave it.
    SetFollowCamProperties(Box<ferroan_protocol::msgs::SetFollowCamProperties>),
    /// `EnvironmentModule.UpdateClientsSunTime`'s `client.SendViewerTime`
    /// (Q569e, `EnvironmentModule.cs` 966 for the advanced form and 982 for
    /// the legacy one): one viewer's sun phase, built by
    /// [`crate::viewer_time::viewer_time_message`]. `LLClientView.SendViewerTime`
    /// (`LLClientView.cs` 3350-3365) writes the six `TimeInfo` fields, the
    /// three legacy constants and the two zero vectors, and sets
    /// `Header.Reliable = false` (3362) and `Header.Zerocoded = true` (3363).
    /// The template marks 150 `Trusted Unencoded`
    /// (`message_template.msg` 3404), so `encode_payload` answers plain coding
    /// and a reliable packet and the circuit's arm overrides both, as the
    /// `InstantMessage` arm does for the pin's own hand-built header. The
    /// pin's throttle category is `Task` (3364), which this circuit models, so
    /// nothing deviates. The packet carries no `AgentData`, so there is no
    /// session to stamp.
    ViewerTime(Box<ferroan_protocol::msgs::SimulatorViewerTimeMessage>),
    /// `LLClientView.SendAdminResponse` (Q858): the (258) `GrantGodlikePowers`
    /// that answers a viewer's own `RequestGodlikePowers` (257), carrying the
    /// level [`crate::GodController::request_god_mode`] settled on as the pin
    /// hands it over — `(uint)m_viewergodlevel`, an int (`GodController.cs`
    /// 219). The narrowing to the packet's one `GodLevel` byte is the client
    /// view's own cast (`LLClientView.cs` 3520), so it happens on the circuit
    /// and not here: a scene-level test reads the level the controller keeps
    /// rather than its truncated shadow. `SendAdminResponse` stamps the client
    /// view's own agent and session (3517-3518) and writes `UUID.Zero` as the
    /// token (`GodController.cs` 210, 219), which the circuit does from its
    /// own two ids and the nil UUID; the template marks 258 `Trusted Unencoded`
    /// (`message_template.msg` 5727), so the circuit carries it reliable and
    /// plain. C# writes it on the `Task` category (3523), which this circuit
    /// models, so nothing deviates.
    GrantGodlikePowers { level: i32 },
    /// `LLClientView.SendLoadURL` (Q368, 3246-3257): one viewer's `LoadURL`
    /// (194), built by [`crate::dialog_wire::load_url`] from the `llLoadURL`
    /// handler's [`crate::dialog::UrlRequest`]. The pin takes all three text
    /// fields through `Util.StringToBytes256` (3250, 3254, 3255), passes the
    /// group flag through (3253) and writes the packet on the `Task` category
    /// (3256), which this circuit models. The template marks 194 `Trusted
    /// Unencoded` (`message_template.msg` 4353) and the packet class sets no
    /// header field, so the circuit's reliable and plain defaults are the
    /// wire's and its arm needs no override. The packet carries no `AgentData`,
    /// so there is no session to stamp.
    LoadURL(Box<ferroan_protocol::msgs::LoadURL>),
    /// `LLClientView.SendDialog` (Q368, 3259-3289) and
    /// `SendTextBoxRequest` (13455-13484): the one `ScriptDialog` packet (190)
    /// both `llDialog` and `llTextBox` reach, built by
    /// [`crate::dialog_wire::script_dialog`] and
    /// [`crate::dialog_wire::text_box_dialog`]. The two senders differ in what
    /// their request carries beyond the owner's resolved name pair both write,
    /// the pair Ferroan reads off the owner's presence — the script's texture
    /// key and the walked labels at the 24-rule for `llDialog`, the body's own
    /// zero image key (13460) and the one `!!llTextBox!!` marker at the
    /// 255-rule (13471) for `llTextBox` — and both write on the `Task` category.
    /// The template marks
    /// 190 `Trusted Zerocoded` (`message_template.msg` 4279), which the
    /// packet class carries, so the circuit's `encode_payload` answers zero
    /// coding and a reliable packet as the wire's. The packet carries no
    /// `AgentData`, so there is no session to stamp.
    ScriptDialog(Box<ferroan_protocol::msgs::ScriptDialog>),
    /// `LLClientView.SendScriptTeleportRequest` (Q368, 3871-3882): one
    /// viewer's `ScriptTeleportRequest` (195), built by
    /// [`crate::dialog_wire::script_teleport_request`] from the
    /// `llMapDestination` handler's [`crate::dialog::TeleportRequest`]. The
    /// sender sets `Header.Zerocoded` by hand (3874) over a template that marks
    /// 195 `Trusted Unencoded` (`message_template.msg` 4371), so the circuit's
    /// arm forces zero coding as the [`AvatarPacket::ViewerTime`] arm does for
    /// 150; the rest of the header is the circuit's default, the pin writing on
    /// the `Task` category (3881). The packet carries no `AgentData`, so there
    /// is no session to stamp.
    ScriptTeleportRequest(Box<ferroan_protocol::msgs::ScriptTeleportRequest>),
    /// `LLClientView.SendViewerEffect` (Q865, 3367-3378): one viewer's
    /// `ViewerEffect` (17), the blocks `Scene.ProcessViewerEffect`
    /// (`Scene.PacketHandlers.cs` 493-529) decided this viewer is to see. The
    /// pin builds one array and hands the same one to every recipient (497,
    /// 523), so the frame holds the packet once behind an `Arc` and clones the
    /// `Arc` per viewer rather than the blocks. C# leaves both `AgentData`
    /// assignments commented out (3371-3372) and writes on the `Task` category
    /// (3377), so the circuit stamps no session and the task outbox carries it;
    /// the template marks 17 `NotTrusted Zerocoded`
    /// (`message_template.msg` 8488), which the generated packet carries, so
    /// `encode_payload` answers the wire's coding and reliability as written.
    ViewerEffect(Arc<ferroan_protocol::msgs::ViewerEffect>),
    /// `LLClientView.SendTaskInventory` (Q856, P5.103): one prim's task
    /// inventory, answered to the viewer that asked for it with a
    /// `RequestTaskInventory` (289). `Scene.RequestTaskInventory`
    /// (`Scene.Inventory.cs` 1882-1890) resolves the local id and calls
    /// `RequestInventoryFile` (`SceneObjectPartInventory.cs` 1521-1680), which
    /// registers the file with [`crate::xfer::XferModule::add_new_file`] and
    /// names it here: the part's UUID as the task id, the serial the cache
    /// settled on, and the name's transport bytes. C# does not build a packet
    /// class for it. It copies a hand-written ten-byte header whose first byte is
    /// `Helpers.MSG_RELIABLE` and whose comment records the choice — "//|
    /// Helpers.MSG_ZEROCODED, not doing spec zeroencode on this" (2964-2969) —
    /// then the id at 10, the serial at 26, the name's length at 28 and the name
    /// at 29 (2971-2988), and writes it on the `Task` category. The generated
    /// `ReplyTaskInventory` is those same bytes with the name's one-byte length
    /// the template's `Variable 1` gives, so the circuit's arm keeps the reliable
    /// flag and overrides only the coding, because the template marks 290
    /// `Zerocoded` where the pin's own header does not. The packet carries no
    /// `AgentData`, so there is no session to stamp. The file itself rides the
    /// feed as [`AvatarPacket::Xfer`] once the viewer asks for it by name.
    ReplyTaskInventory(Box<ferroan_protocol::msgs::ReplyTaskInventory>),
    /// `LLClientView.SendAsset` (Q939, P5.117): the first of the two answers a
    /// `TransferRequest` (153) earns, and the whole of `SendAssetNotFound`
    /// (3810-3821) — the same packet with `Status` at -2 and `Size` at zero.
    /// `SendAsset` (3726-3808) writes the literals `ChannelType` 2 (3741),
    /// `Status` 0 (3742) and `TargetType` 0 (3743), then `Size` from the asset's
    /// length (3755) and `TransferID` from the request's (3756), and picks
    /// `Params` on `AssetRequestSource` alone (3744, 3751): source 2 gets a
    /// **fresh twenty bytes** — `RequestAssetID` at 0..16 (3747) and
    /// `Utils.IntToBytes(asset.Type)` at 16..20 (3748-3749) — and source 3 gets
    /// the request's own block verbatim (3753). The covenant reaches this with
    /// source 2 and a **zero** `RequestAssetID`, because `AssetReceived`
    /// recomputes `requestID` for the two named sources only (13353-13362), so
    /// its answer's first sixteen bytes name nothing. It is written on the
    /// `Asset` category (3758), not on `Task`.
    ///
    /// `SendAssetNotFound` writes the same packet with `Status` -2 (3814) and
    /// `Size` 0 (3817), and never reads `AssetRequestSource` or `RequestAssetID`,
    /// so its parameters are the request's own copy whatever the source (3816).
    ///
    /// This is the packet the pin sends **once** per request; the chunks ride
    /// [`AvatarPacket::TransferPacket`]. The template marks 154 `Zerocoded` and
    /// the pin sets `Header.Zerocoded = true` at 3757 and 3819, so the circuit's
    /// arm needs no coding override. The packet carries no `AgentData`, so there
    /// is no session to stamp.
    TransferInfo(Box<ferroan_protocol::msgs::TransferInfo>),
    /// **One chunk of an asset**, and one feed entry per chunk. `SendAsset`
    /// (3726-3808) sends each chunk as its own packet: the `NumPackets == 1` arm
    /// (3760-3770) sends the whole asset with `Status` 1, and every other count
    /// takes the loop at 3779-3806, which walks the data in
    /// [`crate::asset_transfer::MAX_TRANSFER_BYTES_PER_PACKET`] pieces of 600
    /// bytes and stamps each `TransferPacketPacket` with the request's
    /// `TransferID` (3765, 3784), the literal `ChannelType` 2 (3764, 3783), the
    /// chunk's number from zero (3763, 3782), `Status` 0 on every chunk but the
    /// last and 1 on it (3767, 3795, 3799) and the chunk's own bytes (3766,
    /// 3790), then calls `OutPacket` on the `Asset` category (3769, 3802). A
    /// count of 0 — empty data, 13389 — runs the loop zero times and leaves the
    /// [`AvatarPacket::TransferInfo`] alone.
    ///
    /// One entry per chunk is the pin's own shape and the one
    /// [`AvatarPacket::Xfer`] already uses, and it is what lets the circuit's
    /// reliable window be the bound: a split message is admitted against the
    /// whole of that window at once and the window is 256
    /// (`ferroan_protocol::reliability::MAX_UNACKED`), so a single entry carrying
    /// a run of 257 chunks or more would be held for the life of the connection
    /// and take every packet behind it with it. [`MAX_AVATAR_PACKETS`] is the
    /// other bound, 4096 entries per viewer, and
    /// [`crate::asset_transfer::TRANSFER_BYTES`] is the figure that keeps a run
    /// inside it: 1 MiB is 1748 chunks, 43% of the feed.
    ///
    /// The template marks 17 `Unencoded` — the one of the four transfer messages
    /// it does not mark `Zerocoded` — while the pin sets `Header.Zerocoded = true`
    /// at 3768 and 3801, so the circuit's arm **overrides the coding** to zero,
    /// the shape [`AvatarPacket::Xfer`] and Q856's `ReplyTaskInventory` already
    /// use. The packet carries no `AgentData`, so there is no session to stamp.
    TransferPacket(Box<ferroan_protocol::msgs::TransferPacket>),
    /// `LLClientView.SendTerminateFriend` (Q972, 4167-4174): the (300) a
    /// friendship ends with, and one of the four variants Q972 adds to this enum
    /// for the two doors that end or amend one. `FriendsModule.RemoveFriendship`
    /// (804-832)
    /// deletes both directions (806), re-reads the asker's list (810) and writes
    /// one to the asker at 812; `LocalFriendshipTerminated` (1012-1026) finds the
    /// friend with `LocateClientObject` (1014), writes the second at 1018 and
    /// re-reads the friend's list at 1020. 4170-4172 stamp the **sending**
    /// viewer's own `m_agentId` and `SessionId` and name the other party at
    /// `ExBlock.OtherID`, and 4173 writes it on the `Task` category.
    ///
    /// This variant is the **friend's** copy, the one that reaches a viewer other
    /// than the caller and so rides the frame's feed; the asker's own rides the
    /// answer, as [`AvatarPacket::AvatarPropertiesReply`] rides the answer of the
    /// (169) that asked for it. The region writes `AgentData.AgentID` as the
    /// friend's id and `ExBlock.OtherID` as the asker's and leaves
    /// `AgentData.SessionID` nil for the friend's circuit to stamp from its own
    /// session — the [`AvatarPacket::RegionInfo`] arm's shape, one field of a
    /// packet the frame does not hold. The template marks 300 `NotTrusted
    /// Unencoded` and the packet class sets no header field, so the circuit's
    /// arm needs no override: `fixtures/oracle/packet/TerminateFriendship.bin`
    /// is the 58-byte datagram this shape gives, flagged `0x40`, reliable and
    /// plain.
    TerminateFriendship(ferroan_protocol::msgs::TerminateFriendship),
    /// `LLClientView.SendChangeUserRights` (Q972, 13438-13452): the (321) a
    /// rights change is announced with, and the one packet of the family that
    /// carries **no session**. `FriendsModule.GrantRights` (891-946) stores the
    /// new rights (908), reads `friend.MyFlags` and writes the new value over it
    /// in the cached row (915-916), then writes this to the requester at 919
    /// under the pin's own comment "Always send this back to the original
    /// client"; `LocalGrantRights` (1028-1054) writes the same packet to the
    /// friend at 1044, and only when the XOR of the two rights is not zero
    /// (1043). 13442 stamps the **requester** on both circuits and 13444-13450
    /// fill the one `Rights` block with the friend and the new value, so the two
    /// packets are byte-identical and the region builds both from the same three
    /// ids and ints.
    ///
    /// [`AvatarPacket::OnlineNotification`] and [`AvatarPacket::OfflineNotification`]
    /// come first in a batch where both are owed, because 1035-1041 runs before
    /// 1043-1044, and `TerrainFrame::send_viewer_packets` carries the batch as
    /// one post so that order survives. The template marks 321 `Trusted Unencoded`,
    /// so the circuit writes it reliable and plain with no override, and
    /// `ChangeUserRights.AgentData` carries no `SessionID`: there is nothing to
    /// stamp. `fixtures/oracle/packet/ChangeUserRights.bin` is the 47-byte
    /// datagram this shape gives.
    ChangeUserRights(ferroan_protocol::msgs::ChangeUserRights),
    /// `LLClientView.SendAgentOnline` (Q972, 3446-3462): the (322)
    /// `LocalGrantRights` (1028-1054) raises for the friend when the CanSeeOnline
    /// bit moved and the new rights set it (1037-1038), naming the **requester**
    /// as its one `AgentBlock`. [`AvatarPacket::OfflineNotification`] is 3464-3478
    /// and the same walk for the other branch (1039-1040). Each stamps
    /// `Header.Reliable` itself (3460, 3476) and writes on the `Task` category
    /// (3461, 3477).
    ///
    /// These are the **friend's** copies. The circuit's own `SendAgentOnline` —
    /// the one `PresenceModule.OnRequestOnlineNotification` (142) and
    /// `AddFriendship`'s 757 write — is reached through the answer as a
    /// `ScenePresenceNotifications` and built there from a list of ids rather
    /// than from a packet, which is why two builders of one wire form exist and
    /// neither is a copy of the other. The packet carries no `AgentData`, so
    /// there is no session to stamp; the template marks 322 `Trusted Unencoded`
    /// and the circuit's arm needs no override.
    OnlineNotification(ferroan_protocol::msgs::OnlineNotification),
    /// `LLClientView.SendAgentOffline` (3464-3478), the (323) beside
    /// [`AvatarPacket::OnlineNotification`] and for the same reason: 1039-1040
    /// takes it when the bit moved and the new rights cleared it. The template
    /// marks 323 `Trusted Unencoded`, and
    /// `fixtures/oracle/packet/OfflineNotification.bin` is the 27-byte datagram
    /// one id gives.
    OfflineNotification(ferroan_protocol::msgs::OfflineNotification),
    /// `SendAssetUploadCompleteMessage` (Q931): the one answer a wearable's
    /// upload earns, and the (334) half of the (333)/(334) pair — the viewer
    /// sends `AssetUploadRequest`, the pieces as `SendXferPacket` and the
    /// transaction id in `UpdateInventoryItem`, and this is what comes back.
    /// `LLClientView.cs` 6037-6045 takes the asset's type, the success flag and
    /// the stored asset's full id and writes the three into the packet's one
    /// `AssetBlock` — `Type` at 6040, `Success` at 6041 and `UUID` at 6042, in
    /// that order of assignment and not the template's order of fields — then
    /// forces `Header.Zerocoded = true` (6043) and `OutPacket`s on the `Asset`
    /// category (6044).
    ///
    /// The template marks 334 `Unencoded` (`message_template.msg` 7394-7401), so
    /// as with [`AvatarPacket::XferConfirm`] above and unlike
    /// [`AvatarPacket::RequestXfer`] it is the pin's own header field and not
    /// the template that makes this zero-coded, and the circuit follows the pin
    /// rather than the template. `build_raw` keeps the coding only while it is
    /// not longer (`LLUDPServer.cs` 767-784), and asking for it therefore
    /// promises no zero-coded datagram: the captured
    /// `fixtures/oracle/packet/AssetUploadComplete.bin` carries flag 64 on a
    /// 22-byte payload whose one isolated zero byte costs the coded form a byte,
    /// so there the bit clears and the raw body goes. The pin writes this on the
    /// `Asset` category (6044) and both routers answer it there: each of
    /// [`PacketCategory::of`] and `ferroan_client`'s `avatar_bucket` carries its
    /// own arm, so it rides the asset outbox as the pin's does and joins neither
    /// the eight `Asset`-category deviations [`AvatarPacket::CreateUpdate`]'s
    /// note records nor a row of its own. The packet carries no `AgentData`, so
    /// there is no session to stamp; which viewer it reaches is the frame's
    /// decision alone, and nothing downstream of the feed can correct a wrong
    /// one.
    AssetUploadComplete(ferroan_protocol::msgs::AssetUploadComplete),
}

/// The two fields `SendAttachedSoundGainChange` (`LLClientView.cs`
/// 3341–3348) writes into `DataBlock`: the part's own UUID and the gain it
/// narrows from the `double` `AdjustSoundGain` clamped (`SceneObjectPart.cs`
/// 2211–2214, 2218).
///
/// `gain` stays an `f32` because the packet carries an `F32`, and the clamp
/// that produced it is `AdjustSoundGain`'s own pair of `if`s, not
/// `SendSound`'s `Utils.Clamp`: a NaN survives the first and reaches the
/// packet, while the second answers 1 for it (`crate::sound`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AttachedSoundGainChange {
    /// `DataBlock.ObjectID`: `SceneObjectPart.UUID`, the part the volume
    /// belongs to. The packet carries no sound id, so the viewer reads it off
    /// the object it already knows.
    pub object_id: Uuid,
    /// `DataBlock.Gain`, already narrowed as 2218 narrows it.
    pub gain: f32,
}

/// The seven fields `SendTriggeredSound` writes into `SoundData`, in the
/// order the packet carries them. `handle` is the region handle for
/// `TriggerSoundLimited` (451) and the packet's own `Handle` for
/// `TriggerSound` (206), which `HandleSoundTrigger` reads from the viewer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TriggeredSound {
    pub sound_id: Uuid,
    pub owner_id: Uuid,
    pub object_id: Uuid,
    pub parent_id: Uuid,
    pub handle: u64,
    /// `Position`: the region-local position the sound is triggered at.
    pub position: [f32; 3],
    /// `Gain`, already narrowed to a `float` as the pin narrows it.
    pub gain: f32,
}

/// The five fields `SendPlayAttachedSound` (`LLClientView.cs` 3306–3318)
/// writes into `DataBlock`, in the packet's own order — the block carries
/// `SoundID`, `ObjectID`, `OwnerID`, `Gain` and `Flags`, and the sender's
/// parameter order at the two call sites is
/// `(soundID, objectID, ownerID, (float)gain, flags)` (`SoundModule.cs`
/// 147–148 and 158–159), object before owner.
///
/// `gain` stays an `f32` because the packet carries an `F32` and the pin
/// narrows at 147 and 158; `flags` is the word `PlayAttachedSound` sends —
/// the caller's `bflags` with the part's queue bit OR-ed in when the part
/// queues (132–133). The pin's `position` parameter never reaches this
/// packet: the method's body never reads it (docs/found/Q613.md).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AttachedSound {
    pub sound_id: Uuid,
    pub object_id: Uuid,
    pub owner_id: Uuid,
    pub gain: f32,
    pub flags: u8,
}

/// The three fields `SendPreLoadSound` (`LLClientView.cs` 3291–3304) writes
/// into its one `DataBlock`, in the packet's own order — `ObjectID`,
/// `OwnerID`, `SoundID`. Both `PreloadSound` overloads send the part's own
/// uuid and owner (`SoundModule.cs` 291 and 311).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreloadSound {
    pub object_id: Uuid,
    pub owner_id: Uuid,
    pub sound_id: Uuid,
}

// Normalization follows OpenMetaverse.Types/Vector3.cs at a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b.
/*
 * Copyright (c) 2006-2016, openmetaverse.co
 * All rights reserved.
 *
 * - Redistribution and use in source and binary forms, with or without
 *   modification, are permitted provided that the following conditions are met:
 *
 * - Redistributions of source code must retain the above copyright notice, this
 *   list of conditions and the following disclaimer.
 * - Neither the name of the openmetaverse.co nor the names
 *   of its contributors may be used to endorse or promote products derived from
 *   this software without specific prior written permission.
 *
 * THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
 * AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
 * IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
 * ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE
 * LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
 * CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
 * SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
 * INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
 * CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
 * ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
 * POSSIBILITY OF SUCH DAMAGE.
 */
/// Per-viewer state of `ScenePresence.checkCameraCollision` and
/// `RayCastCameraCallback` (`ScenePresence.cs` 2640–2742):
/// `m_doingCamRayCast`, `m_lastCameraRayCastPos`, `m_lastCameraRayCastCam`,
/// `CameraConstraintActive` and `m_lastCameraCollisionPlane`.
pub(crate) struct CameraConstraint {
    active: bool,
    last: [f32; 4],
    casting: bool,
    last_pos: [f32; 3],
    last_cam: [f32; 3],
}

impl Default for CameraConstraint {
    fn default() -> Self {
        Self {
            active: false,
            last: [0.0, 0.0, 0.0, 1.0],
            casting: false,
            last_pos: [0.0; 3],
            last_cam: [0.0; 3],
        }
    }
}

/// What one `checkCameraCollision` did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum CameraCheck {
    /// Nothing to send and no ray.
    Idle,
    /// `UpdateCameraCollisionPlane` sent this plane.
    Plane([f32; 4]),
    /// `RaycastWorld` with this ray. The reply goes to [`CameraConstraint::callback`].
    Cast(ferroan_physics::CameraRay),
}

/// The far reset `checkCameraCollision` sends (`ScenePresence.cs` 2649 and 2682).
const FAR_RESET: [f32; 4] = [0.9, 0.0, 0.361, -10000.0];
/// The reset `RayCastCameraCallback` sends on a miss (2736).
const MISS_RESET: [f32; 4] = [0.9, 0.0, 0.361, -9000.0];

impl CameraConstraint {
    /// `checkCameraCollision`. `supported` is `SupportsRayCast()`. `seated`
    /// is `ParentID != 0`. `position` is `AbsolutePosition` and `camera` is
    /// `CameraPosition`.
    pub(crate) fn check(
        &mut self,
        supported: bool,
        mouse_look: bool,
        seated: bool,
        position: [f32; 3],
        camera: [f32; 3],
    ) -> CameraCheck {
        if self.casting || !supported {
            return CameraCheck::Idle;
        }
        if mouse_look || seated {
            return self.release(FAR_RESET);
        }
        let mut origin = position;
        origin[2] += 1.0;
        if approx_equals(origin, self.last_pos, 0.2) && approx_equals(camera, self.last_cam, 0.2) {
            return CameraCheck::Idle;
        }
        self.last_cam = camera;
        self.last_pos = origin;
        let mut to_cam = [
            camera[0] - origin[0],
            camera[1] - origin[1],
            camera[2] - origin[2],
        ];
        let squared = to_cam[0] * to_cam[0] + to_cam[1] * to_cam[1] + to_cam[2] * to_cam[2];
        if squared > 0.01 && squared < 400.0 {
            // `(float)Math.Sqrt` of a float is the float square root.
            let length = squared.sqrt();
            let scale = 1.0 / length;
            to_cam = to_cam.map(|x| x * scale);
            self.casting = true;
            return CameraCheck::Cast(ferroan_physics::CameraRay {
                origin,
                direction: to_cam,
                length: length + 1.0,
            });
        }
        self.release(FAR_RESET)
    }

    /// The reset branch: send `plane` and clear the constraint, if one is active.
    fn release(&mut self, plane: [f32; 4]) -> CameraCheck {
        if !self.active {
            return CameraCheck::Idle;
        }
        let sent = self.update(plane);
        self.active = false;
        sent.map_or(CameraCheck::Idle, CameraCheck::Plane)
    }

    /// `UpdateCameraCollisionPlane`: send only a changed plane.
    fn update(&mut self, plane: [f32; 4]) -> Option<[f32; 4]> {
        if plane == self.last {
            return None;
        }
        self.last = plane;
        Some(plane)
    }

    /// `RayCastCameraCallback`. Always clears the cast in flight.
    pub(crate) fn callback(
        &mut self,
        ray: ferroan_physics::CameraReply,
        viewer: u32,
        solid: bool,
    ) -> Option<[f32; 4]> {
        self.casting = false;
        if ray.hit && ray.id != viewer {
            if ray.id != 0 && !solid {
                return None;
            }
            let point = ray.position_bits.map(f32::from_bits);
            let normal = ray.normal_bits.map(f32::from_bits);
            if !point.into_iter().chain(normal).all(f32::is_finite) {
                return None;
            }
            let round =
                |x: f32, scale: f64| ((f64::from(x) * scale).round_ties_even() / scale) as f32;
            let point = point.map(|x| round(x, 10.0));
            let normal = normal.map(|x| round(x, 100.0));
            let squared = normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2];
            let n = camera_normal(normal, squared);
            self.active = true;
            self.update([
                n[0],
                n[1],
                n[2],
                point[0] * n[0] + point[1] * n[1] + point[2] * n[2],
            ])
        } else if self.active {
            self.active = false;
            self.update(MISS_RESET)
        } else {
            None
        }
    }
}

/// OpenMetaverse `Vector3.ApproxEquals(vec, tolerance)`: each axis within
/// `tolerance`, or within `float.Epsilon` relative to the larger magnitude.
fn approx_equals(a: [f32; 3], b: [f32; 3], tolerance: f32) -> bool {
    a.into_iter().zip(b).all(|(a, b)| {
        let dif = (a - b).abs();
        dif <= tolerance || dif <= a.abs().max(b.abs()) * f32::from_bits(1)
    })
}

fn camera_normal(normal: [f32; 3], squared: f32) -> [f32; 3] {
    if squared <= 1e-6 {
        return [0.0; 3];
    }
    let length = squared.sqrt();
    // Vector3.Normalize uses DIVPS when .NET's Sse41.IsSupported.
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    if std::is_x86_feature_detected!("sse4.1") {
        return normal.map(|x| x / length);
    }
    let reciprocal = 1.0 / length;
    normal.map(|x| x * reciprocal)
}

/// Which of 1037-1040's two notices a record holds.
///
/// Two variants and not a flag, because what a record holds is the **fact** and
/// not the packet: the notice is built out of it when the feed has room for it
/// ([`OwedSlot::packet`]), and `SendAgentOnline` (3446-3462) and
/// `SendAgentOffline` (3464-3478) differ in the id they write and in nothing
/// else, so one variant per fact would carry the same information as a bool and
/// read as neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwedNotice {
    /// 1037-1038: the rights the requester just granted carry CanSeeOnline.
    Online,
    /// 1039-1040: they do not.
    Offline,
}

/// What one friendship door leaves a viewer's feed owing about one other agent,
/// as the post [`AvatarPackets::push_owed`] takes.
///
/// The door's payload and not a [`Vec<AvatarPacket>`], because the packets
/// cannot be built at the door: the feed is the only place that knows the room,
/// and a record has to outlive the call that wrote it. The region keeps the
/// decisions — 1033's XOR, 1034's bit gate and 1043's gate all run there — and
/// this says **what** is owed; the feed turns it into packets when a drain has
/// room for all of them.
///
/// The viewer is not here. `to` on the frame's arm is the recipient's own agent
/// id, which is the same figure, and [`AvatarPackets::push_owed`] takes it from
/// the caller rather than from a field the region would have to fill in twice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewerOwed {
    /// The other agent: the requester on a rights door and the asker on a
    /// termination. It is the key the record stands under, so a later grant from
    /// the same agent merges into the record that stands.
    pub other: Uuid,
    /// 1037-1040's notice, when 1034's `onlineBitChanged` is set.
    pub notice: Option<OwedNotice>,
    /// 1044's (321) value, when 1043's `changedRights` is not zero.
    pub rights: Option<i32>,
    /// 1018's (300): the friendship ended. A slot of its own and not a notice,
    /// because `LocalFriendshipTerminated` (1012-1026) writes no notice at all.
    pub terminated: bool,
}

impl ViewerOwed {
    /// Whether the door owed nothing, which is 1043's gate answering: the XOR
    /// moved nothing, so there is no notice and no (321) and the post merges no
    /// slot, takes no room and is not a refusal.
    pub fn is_empty(&self) -> bool {
        self.notice.is_none() && self.rights.is_none() && !self.terminated
    }

    /// The facts in the order the pin's `OutPacket` calls wrote them.
    ///
    /// Terminate first because 1018 is the earlier line, then the notice at
    /// 1037-1040, then the (321) at 1044. No door carries more than one of the
    /// three families — `local_terminated` writes (300) alone and
    /// `local_grant_rights` writes the notice and the (321) together — so this
    /// order is decided within one post, and a record's own order across posts is
    /// [`OwedSlot::rank`]'s, which is this same figure.
    fn slots(&self) -> Vec<OwedSlot> {
        let mut slots = Vec::new();
        if self.terminated {
            slots.push(OwedSlot::Terminate);
        }
        if let Some(notice) = self.notice {
            slots.push(OwedSlot::Notice(notice));
        }
        if let Some(rights) = self.rights {
            slots.push(OwedSlot::Rights(rights));
        }
        slots
    }
}

/// One owed fact about one other agent, held in the order the pin's three
/// `OutPacket` calls write.
///
/// A slot carries the **value** and not a built packet, which is what makes a
/// record small and what lets a later grant overwrite an earlier one without
/// touching the queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OwedSlot {
    /// `SendTerminateFriend` (300), from 1018.
    Terminate,
    /// `SendAgentOnline` (322) or `SendAgentOffline` (323), from 1037-1040.
    Notice(OwedNotice),
    /// `SendChangeUserRights` (321), from 1044.
    Rights(i32),
}

impl OwedSlot {
    /// Whether this and `other` are the same fact, which is the merge rule's
    /// whole question: a later grant **overwrites** the slot of the same fact and
    /// **joins** one of another. A record holds at most one slot per family, so
    /// this is the same question [`Self::rank`] answers by family.
    fn same_fact(a: Self, other: Self) -> bool {
        matches!(
            (a, other),
            (Self::Terminate, Self::Terminate)
                | (Self::Notice(_), Self::Notice(_))
                | (Self::Rights(_), Self::Rights(_))
        )
    }

    /// Where this family stands in a record, which is the order the pin writes
    /// them: 1018's (300), then 1037-1040's notice, then 1044's (321).
    ///
    /// The record's order is the pin's line order and **not** the order the posts
    /// arrived in, and the difference is the whole of the review's first FIX of
    /// 2 January 2027: a merge that kept a slot where the fact it already held
    /// stood carried the first post's rights position into the second, so the
    /// notice 1040 owes was appended behind the (321) 1044 moved to and the
    /// recipient read 1044 before 1040. Ranking the three families puts the
    /// notice ahead of the rights whichever slot was created first.
    fn rank(self) -> u8 {
        match self {
            Self::Terminate => 0,
            Self::Notice(_) => 1,
            Self::Rights(_) => 2,
        }
    }

    /// The packet this slot is, built for `owner`'s circuit against `other`.
    ///
    /// The two ids swap roles between the families, and each is the pin's own:
    /// (300) stamps the **friend** as `AgentData.AgentID` and the ex-requester as
    /// `ExBlock.OtherID` (1018-1019, read to `friend`'s circuit), while the
    /// notice and the (321) stamp the **requester** — `agent_block[0].agent_id`
    /// at 1038-1040 and `agent_data.agent_id` at 1044, which 13442 does on both
    /// circuits — and carry the friend as `rights[0].agent_related`.
    fn packet(self, owner: Uuid, other: Uuid) -> AvatarPacket {
        match self {
            Self::Terminate => AvatarPacket::TerminateFriendship(TerminateFriendship {
                agent_data: terminate_friendship::AgentData {
                    agent_id: owner,
                    session_id: Uuid::nil(),
                },
                ex_block: terminate_friendship::ExBlock { other_id: other },
            }),
            Self::Notice(OwedNotice::Online) => {
                AvatarPacket::OnlineNotification(OnlineNotification {
                    agent_block: vec![online_notification::AgentBlock { agent_id: other }],
                    omitted_trailing_blocks: 0,
                })
            }
            Self::Notice(OwedNotice::Offline) => {
                AvatarPacket::OfflineNotification(OfflineNotification {
                    agent_block: vec![offline_notification::AgentBlock { agent_id: other }],
                    omitted_trailing_blocks: 0,
                })
            }
            Self::Rights(rights) => AvatarPacket::ChangeUserRights(ChangeUserRights {
                agent_data: change_user_rights::AgentData { agent_id: other },
                rights: vec![change_user_rights::Rights {
                    agent_related: owner,
                    related_rights: rights,
                }],
                omitted_trailing_blocks: 0,
            }),
        }
    }
}

/// What one viewer's feed owes about one other agent: the record
/// [`AvatarPackets::push_owed`] stands beside the queues and merges a later
/// change into, one record per other agent and not per fact.
///
/// One record per pair and not per fact, so the bound on the number of records
/// is the bound on the number of pairs a viewer's circuit can be behind on, and
/// [`MAX_OWED_AGENTS`] is that bound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OwedAgent {
    /// The viewer whose circuit the record's packets are built for. Held per
    /// record and not once per feed because `take` and `take_on` build the
    /// packets and neither is told whose feed it is draining.
    viewer: Uuid,
    /// The other agent, which is also the key this record stands under.
    other: Uuid,
    /// The facts owed, in [`OwedSlot::rank`]'s order: 1018, 1037-1040 and 1044.
    slots: Vec<OwedSlot>,
}

impl OwedAgent {
    /// How many packets this record is, one per slot.
    ///
    /// The figure the feed measures against [`AvatarPackets::fits`] **before** it
    /// builds any of them, which is the review's second FIX of 2 January 2027:
    /// both doors used to build the packets and then measure the built vector, so
    /// a drain with no room built every standing record and threw it away. One
    /// packet per slot is what [`Self::packets`] maps, so the measure is the same
    /// figure and the build is what moves.
    fn width(&self) -> usize {
        self.slots.len()
    }

    /// The packets this record is, in its own slot order.
    fn packets(&self) -> Vec<AvatarPacket> {
        self.slots
            .iter()
            .map(|slot| slot.packet(self.viewer, self.other))
            .collect()
    }
}

/// The packets waiting for one viewer's circuit, one queue per
/// [`PacketCategory`].
#[derive(Debug, Default)]
pub(crate) struct AvatarPackets {
    /// One queue per category, in [`PacketCategory::ALL`]'s order. Three queues
    /// and not one: the pin services three outboxes independently and a circuit
    /// that could only take the feed's head could not reach a task packet
    /// behind a full asset bucket's chunks (Q939).
    queues: [VecDeque<AvatarPacket>; PacketCategory::ALL.len()],
    /// Bytes of transfer answer this queue still holds, against
    /// [`transfer.bytes`](../../../docs/limits/transfer.bytes.md).
    ///
    /// The figure is what the queue **carries** and not what the session has
    /// spent: [`Self::push`] adds a chunk's data and [`Self::take`] gives it
    /// back as the circuit takes the chunk, so a viewer who reads one notecard
    /// after another is charged only for the runs still waiting. It lives here
    /// and not in the scene's tally because this is the only place that knows
    /// what has left, and a figure held where the drain cannot be seen is a
    /// figure that never comes down.
    transfer_bytes: usize,
    /// The records this viewer's feed owes about other agents, keyed by that
    /// agent, at most [`MAX_OWED_AGENTS`] of them.
    ///
    /// [`Self::push_owed`] merges what a friendship door wrote into the record
    /// for the other agent it names — overwriting a slot of the same fact and
    /// joining one of another — and the packets are built from the record only
    /// when a drain has room for all of them ([`Self::offer_owed`]), measured on
    /// the record's width before a single one is built. A record is **state** and
    /// not packets, which is what Q972's review measured the other shape against:
    /// the first one retained the refused batch as packets counted beside the
    /// queues, so a batch parked with one slot free left the viewer owing 4,097
    /// out of a bound of 4,096 and a second rights grant replaced the notice the
    /// first one owed. See
    /// [`region.avatar-preserved`](../../../docs/limits/region.avatar-preserved.md).
    owed: BTreeMap<Uuid, OwedAgent>,
    /// Packets this feed has built out of its standing records, counted under
    /// `cfg(test)` and by nothing else.
    ///
    /// A record that does not fit builds nothing, and the only way a test can say
    /// so is to count what was built: the packets a refused build makes and
    /// throws away leave no trace in the queues, in the records or in a refusal,
    /// because a refusal there is wrong by exactly the amount the build cost.
    #[cfg(test)]
    builds: usize,
}

impl AvatarPackets {
    /// Slots every category's queue holds, which is what
    /// [`MAX_AVATAR_PACKETS`] counts.
    pub(crate) fn queued(&self) -> usize {
        self.queues.iter().map(VecDeque::len).sum()
    }

    /// Whether `len` more packets fit [`MAX_AVATAR_PACKETS`].
    ///
    /// The figure is the queues' own and not a figure that grows with what the
    /// records hold: a record is state and not packets, so a feed holds
    /// `queued()` packets and nothing else, plus however many a drain builds out
    /// of the records when it has room for all of them
    /// ([`Self::offer_owed`]). Every door that adds a packet measures against
    /// this one figure — [`AvatarPackets::push`] one at a time,
    /// [`AvatarPackets::push_all`] a whole reply and [`AvatarPackets::push_owed`]
    /// a record's packets — so a viewer holds no packet past the bound however
    /// many records stand. Q972's review measured the shape this replaced: the
    /// refused batch retained as packets and counted here beside the queues, under
    /// which a viewer whose circuit never drained owed 4,097 out of 4,096.
    ///
    /// A standing record is measured against it on [`OwedAgent::width`] and **not**
    /// on a built vector, so the answer is the same figure the build would have
    /// returned and the build happens only when it says yes.
    fn fits(&self, len: usize) -> bool {
        self.queued().saturating_add(len) <= MAX_AVATAR_PACKETS
    }

    /// Queue one packet. Past [`MAX_AVATAR_PACKETS`] in the queues the packet is
    /// refused.
    /// A minimap update replaces one still waiting at the back: the circuit
    /// has not taken the older list, and the viewer keeps only the newest.
    ///
    /// A [`AvatarPacket::TransferPacket`] is also accounted against
    /// `transfer.bytes`. The accounting is not the bound: the answer's own
    /// caller measures the whole reply against the figure before it queues the
    /// first entry, so by the time a chunk reaches here the run has room, and
    /// refusing one mid-run would leave the viewer a header with no data behind
    /// it. What this does is keep the figure true in both directions, so the
    /// next answer is measured against what the circuit has not taken.
    pub(crate) fn push(&mut self, packet: AvatarPacket) -> bool {
        let category = PacketCategory::of(&packet);
        if let AvatarPacket::Coarse(_) = &packet
            && let Some(last @ AvatarPacket::Coarse(_)) = self.queues[category.slot()].back_mut()
        {
            *last = packet;
            return true;
        }
        // One packet against the one figure every door measures, so a record
        // standing behind a stalled circuit takes no room out of the queues'
        // share and the queues take none of a record's; the reason `fits` gives.
        if !self.fits(1) {
            refuse(
                REGION_AVATAR_PACKETS,
                Kind::Hard,
                MAX_AVATAR_PACKETS as u64,
                self.queued() as u64 + 1,
                "avatar-packets",
            );
            return false;
        }
        if let AvatarPacket::TransferPacket(chunk) = &packet {
            self.transfer_bytes = self
                .transfer_bytes
                .saturating_add(chunk.transfer_data.data.len());
        }
        self.queues[category.slot()].push_back(packet);
        true
    }

    /// Queue a whole reply, or none of it.
    ///
    /// A transfer answer is one [`AvatarPacket::TransferInfo`] and then its
    /// chunks, and the viewer reads `Size` off the header before the chunks
    /// arrive, so a header that lands without them is a notecard panel that waits
    /// forever: every refusal in that family is the pin's own bare `return` and
    /// nothing on the wire says the read failed. [`MAX_AVATAR_PACKETS`] is the
    /// bound that can separate the two, so the room is measured for the **whole**
    /// reply under one hold of the queue's lock and the reply is then queued whole
    /// or refused whole, once, on that id.
    ///
    /// The measurement counts every entry in the batch, so a batch carrying a
    /// `CoarseLocationUpdate` that would replace one waiting at the back is
    /// counted a slot long; no reply this door carries does, and being strict here
    /// costs an answer that would have fitted rather than admitting one that would
    /// not. [`Self::push`] keeps refusing on its own past the bound — the same
    /// figure, measured one packet at a time — because the two doors measure at
    /// different moments: a chunk that reaches `push` from here has already been
    /// measured under this one hold, and a chunk that gets there any other way
    /// has not.
    ///
    /// The figure measured against is what the queues hold and nothing beside
    /// them ([`Self::fits`]), so a record standing for a friend this viewer's
    /// friendship door has not been served takes no room out of this reply's
    /// share and this reply takes none of the record's. The two doors share one
    /// bound and neither is served by spending the other's room; what a record
    /// leaves is packets like any other, counted here by the drain that builds it.
    ///
    /// [`transfer.bytes`](../../../docs/limits/transfer.bytes.md) is not measured
    /// here. The frame measures the answer's bytes ahead of the cut that turns it
    /// into chunks (`scene_asset_transfer.rs` 943), and this counts entries; the
    /// two doors are independent and neither leaks into the other.
    pub(crate) fn push_all(&mut self, packets: Vec<AvatarPacket>) -> bool {
        let total = self.queued().saturating_add(packets.len());
        if total > MAX_AVATAR_PACKETS {
            refuse(
                REGION_AVATAR_PACKETS,
                Kind::Hard,
                MAX_AVATAR_PACKETS as u64,
                total as u64,
                "avatar-packets",
            );
            return false;
        }
        for packet in packets {
            // Cannot refuse. The room above was measured for the whole reply and
            // this holds the queue's lock, so nothing between the two loops takes
            // a slot; the `Coarse` case in `push` cannot fire either, a reply
            // carries no minimap update, and if one ever did it would replace the
            // back rather than take a slot the measurement already paid for.
            let _ = self.push(packet);
        }
        true
    }

    /// Leave a friendship door's facts with this viewer's feed, as a **record**
    /// ([`ViewerOwed`], Q972's second FIX).
    ///
    /// [`Self::push_all`] is the transfer answer's door and a refusal there loses
    /// the reply for good, which is right for it: the pin writes a header and its
    /// chunks straight onto an outbox that refuses nothing, so a refusal is
    /// already a divergence and the family's own bare `return` is what the viewer
    /// gets. This is the friendship door's (`Request::ViewerPackets`'s arm, via
    /// `Scene::send_owed`), and there the two packets 1028-1054 writes are **one**
    /// update that nothing downstream can repeat: 916 wrote the new rights into
    /// the requester's row before 926 ran and ungated by any answer, so a repeat
    /// of the same grant reads them back and 1033's `changedRights` is 0, which
    /// makes 1043's gate an empty post. A post refused there is a rights update
    /// the friend's viewer never hears and no later call resends.
    ///
    /// So the facts go into [`Self::owed`] as a record and [`Self::offer_owed`]
    /// builds the packets out of it when a drain has room for all of them — the
    /// drain the circuit runs when its window opens again, which is the only thing
    /// that can free a slot. The record is not packets, and that is the whole of
    /// the second shape: the first retained the refused batch **as packets** and
    /// counted them against [`MAX_AVATAR_PACKETS`] beside the queues, so a viewer
    /// whose circuit never drained owed 4,097 out of a bound of 4,096 and a
    /// checked-in assertion expected the figure. A record holds three slots at
    /// most and no packet, and the bound it answers to is [`MAX_OWED_AGENTS`]'s
    /// and not the packet bound's.
    ///
    /// One record per pair, and a second post about the same pair **merges** into
    /// it rather than replacing it. A later grant states a later fact, so the slot
    /// of the same fact is overwritten and one of another fact joins it, and the
    /// record is then put into [`OwedSlot::rank`]'s order — 1018, 1037-1040, 1044
    /// — so the notice stands ahead of the (321) whatever order the posts arrived
    /// in: a revocation the bound refused and a later grant both stand, the notice
    /// first and the (321) at the value the later grant moved to, which is what
    /// 1037-1044 writes at the pin when nothing refuses. Two shapes came before
    /// this one and the reviews found each in turn: the second grant's batch
    /// **replaced** the first's, the owed offline notice was erased and the viewer
    /// was left showing the requester online; then a rights-only record kept its
    /// slot's position and put the next grant's notice behind the (321) the same
    /// grant moved to
    /// ([docs/found/Q972.md](../../../docs/found/Q972.md)).
    ///
    /// An empty post is admitted and merges nothing: 1043's gate leaves nothing to
    /// write when the XOR moved nothing, and
    /// [`ViewerFeed::send_avatar_reply`] documents the same empty post. What a
    /// record leaves is behind whatever the queues already hold rather than in
    /// front of it, which is the pin's own order — the packets written before the
    /// refusal were written first — at the cost of arriving after traffic the
    /// viewer received no earlier than the record did.
    pub(crate) fn push_owed(&mut self, viewer: Uuid, owed: ViewerOwed) -> bool {
        if owed.is_empty() {
            return true;
        }
        // The cap bounds the records and not the packets beside them, and only a
        // record that does not stand yet takes one: a fact about a pair the feed
        // is already owed merges into the record that stands and costs nothing.
        if !self.owed.contains_key(&owed.other) && self.owed.len() >= MAX_OWED_AGENTS {
            refuse(
                REGION_AVATAR_PRESERVED,
                Kind::Soft,
                MAX_OWED_AGENTS as u64,
                self.owed.len() as u64 + 1,
                "avatar-preserved",
            );
            return false;
        }
        let mut record = self.owed.remove(&owed.other).unwrap_or(OwedAgent {
            viewer,
            other: owed.other,
            slots: Vec::new(),
        });
        for slot in owed.slots() {
            // Overwrite the slot of the same fact, or join with one of another.
            match record
                .slots
                .iter()
                .position(|held| OwedSlot::same_fact(*held, slot))
            {
                Some(at) => record.slots[at] = slot,
                None => record.slots.push(slot),
            }
        }
        // The pin's line order and not the posts' arrival order (1018, 1037-1040,
        // 1044), which is the review's first FIX of 2 January 2027: a grant that
        // moved only the (321) leaves a rights slot standing, and a merge that
        // keeps that slot's position puts the notice the next grant owes **behind**
        // the (321) it moves to. Ranking the families puts 1040's notice ahead of
        // 1044's (321) whichever slot was created first.
        record.slots.sort_by_key(|slot| slot.rank());
        // The record left the map above and stays out while its packets are built
        // and pushed, because `push` takes `&mut self` and the map is part of
        // `self`.
        //
        // The room is measured on the record's **width** and the build follows it,
        // never the other way round: a record is one packet per slot, so `width`
        // is the figure `packets` would have returned, and measuring before the
        // build is the review's second FIX of the same day. Both doors used to
        // build and then measure the built vector, so this door rebuilt the whole
        // record on every post a full feed refused.
        if !self.fits(record.width()) {
            // No room, so the record stands and the next drain that leaves room
            // builds it. Reported on the id that holds the records with
            // `Action::Delay`, and that id's **refusal** is not fired, because
            // nothing was refused out of the bound — the packets were never
            // built.
            self.owed.insert(record.other, record);
            hit(&Hit {
                id: REGION_AVATAR_PRESERVED,
                kind: Kind::Soft,
                configured: MAX_OWED_AGENTS as u64,
                observed: self.owed.len() as u64,
                action: Action::Delay,
                route: "avatar-preserved",
                agent_id: None,
            });
            return false;
        }
        let packets = record.packets();
        #[cfg(test)]
        self.count_build(&packets);
        for packet in packets {
            // Cannot refuse, for the reason `push_all` gives: the room above was
            // measured for the whole record a moment ago, and a `Coarse`
            // replacement in `push` gives a slot back rather than taking one. A
            // friendship door writes neither.
            let _ = self.push(packet);
        }
        true
    }

    /// Build the records' packets into the queues, for as many as fit.
    ///
    /// Called at the top of [`Self::take`] and [`Self::take_on`], so the offer is
    /// made **before** the packets are counted out: the drain that frees the room
    /// and the build of what waited behind it are one step, and a record offered
    /// after the drain would have to wait for the next one. When the room is still
    /// short the record goes back untouched and the drain takes what the queues
    /// hold, so a feed at the bound serves the bound first and the records on the
    /// next drain — they are behind the traffic the pin wrote before them too, and
    /// the circuit reaches them in that order.
    ///
    /// Each record is tried **whole**: a record is all of its slots or none, which
    /// is the pin's own order inside a record and the reason a drain cannot hand
    /// back 1040's notice with 1044's (321) left standing behind it. The records
    /// are tried in key order and not in the order the doors wrote them, and the
    /// pass goes on past a record it leaves, because a smaller one behind it can
    /// still fit.
    ///
    /// A record that does not fit is measured on its [`OwedAgent::width`] and its
    /// packets are **not** built to find out. That is the review's second FIX of
    /// 2 January 2027 and it is the whole cost of this method: the offer runs at
    /// the top of every drain, the circuit asks the feed one packet at a time, and
    /// a pass over the bound's 4,096 records used to build and discard 8,192
    /// packets on every one of those asks for as long as the feed stayed full.
    fn offer_owed(&mut self) {
        let keys: Vec<Uuid> = self.owed.keys().copied().collect();
        for key in keys {
            // The record leaves the map while its packets are built and pushed,
            // because `push` takes `&mut self` and the map is part of `self`. A
            // record whose packets reached the queues does not go back: the queue
            // holds the fact from here on, and a record standing beside it would
            // build the same packets again on the next drain.
            let Some(record) = self.owed.remove(&key) else {
                continue;
            };
            // The width before the build, for the reason `push_owed` gives: this
            // runs at the top of every `take` and `take_on`, the circuit asks one
            // packet at a time, and a build a drain cannot admit is work paid on
            // every ask for as long as the feed stays full.
            if !self.fits(record.width()) {
                self.owed.insert(key, record);
                continue;
            }
            let packets = record.packets();
            #[cfg(test)]
            self.count_build(&packets);
            for packet in packets {
                // Cannot refuse: the room was measured for the whole record a
                // moment ago and nothing between here and the loop takes a slot.
                let _ = self.push(packet);
            }
        }
    }

    /// Up to `max` packets, the task category's oldest first, then the land
    /// category's, then the asset's: [`PacketCategory::ALL`]'s order, which is
    /// the order `LLUDPServer.DequeueOutgoing` (528-540) inspects the pin's own
    /// three outboxes in.
    ///
    /// One queue's worth of order is what this gives and no more. The three
    /// categories were never one order in the pin — it writes each packet
    /// straight onto the outbox of its own category — and a caller that wants
    /// one category's packets and the others left where they are asks
    /// [`Self::take_on`].
    ///
    /// Every transfer chunk this gives back releases its own data from
    /// [`Self::transfer_bytes`], which is what lets an ordinary session keep
    /// opening items: the room a run took is the room the circuit taking it
    /// frees. The room this frees is also the only room a standing record waits
    /// for, so the drain builds them first ([`Self::offer_owed`]) and a record
    /// that did not fit the queues before the drain can be among what the drain
    /// gives back.
    pub(crate) fn take(&mut self, max: usize) -> Vec<AvatarPacket> {
        self.offer_owed();
        let mut taken = Vec::new();
        for queue in &mut self.queues {
            let room = max.saturating_sub(taken.len());
            if room == 0 {
                break;
            }
            let count = room.min(queue.len());
            if count > 0 {
                taken.extend(queue.drain(..count));
            }
        }
        Self::release(&mut self.transfer_bytes, &taken);
        taken
    }

    /// Up to `max` packets of one category, oldest first. The other two
    /// categories stay in their own queues, in their own order, and this is the
    /// door that lets a circuit serve a category the feed's head cannot reach:
    /// a transfer answer's chunks fill the asset queue and a health update
    /// waiting behind them is still the task queue's head (Q939).
    ///
    /// Standing records are offered here too, and every packet a record builds
    /// lands in the **task** queue whatever `category` is: all four friendship
    /// packets are [`PacketCategory::Task`] ([`PacketCategory::of`]), and the
    /// door is called once per category per pass, so a rights pair standing behind
    /// a full task queue is in the task queue by the time this pass reaches it.
    /// A land or asset ask offers it and answers with a queue it is not on; the
    /// task ask of the same pass hands it back behind that backlog.
    pub(crate) fn take_on(&mut self, category: PacketCategory, max: usize) -> Vec<AvatarPacket> {
        self.offer_owed();
        let queue = &mut self.queues[category.slot()];
        let count = max.min(queue.len());
        let taken: Vec<AvatarPacket> = queue.drain(..count).collect();
        Self::release(&mut self.transfer_bytes, &taken);
        taken
    }

    /// Drops every chunk this gives back out of the running byte figure.
    fn release(figure: &mut usize, taken: &[AvatarPacket]) {
        for packet in taken {
            if let AvatarPacket::TransferPacket(chunk) = packet {
                *figure = figure.saturating_sub(chunk.transfer_data.data.len());
            }
        }
    }

    /// Bytes of transfer answer this queue still carries.
    pub(crate) fn transfer_outstanding(&self) -> usize {
        self.transfer_bytes
    }

    /// Slots every category's queue holds, which is what [`MAX_AVATAR_PACKETS`]
    /// counts.
    ///
    /// A test reads this too, for the reason it always did: a test that
    /// **stages** a full queue has to know whether the staging took every slot
    /// it claimed, or a run left short would leave room the answer under test
    /// was meant not to have and pass for the wrong reason.
    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.queued() == 0
    }

    /// Records this feed stands, which is the figure [`MAX_OWED_AGENTS`] bounds
    /// and the only one a test can read: a record holds no packet, so the queues'
    /// own figure cannot see one, and the two figures are the whole of what a
    /// stalled circuit holds.
    #[cfg(test)]
    pub(crate) fn owed_records(&self) -> usize {
        self.owed.len()
    }

    /// Packets built out of the standing records on this feed ([`Self::builds`]),
    /// the figure a case reads before and after a drain to say whether that drain
    /// built anything it could not admit.
    #[cfg(test)]
    pub(crate) fn builds(&self) -> usize {
        self.builds
    }

    /// Count what a record's build made, under `cfg(test)` only.
    #[cfg(test)]
    fn count_build(&mut self, packets: &[AvatarPacket]) {
        self.builds = self.builds.saturating_add(packets.len());
    }
}

/// The rotation `CreateAvatarUpdateBlock` writes: X and Y are zeroed when the
/// avatar neither flies nor sits on an object.
pub(crate) fn block_rotation(rotation: [f32; 4], full: bool) -> [f32; 4] {
    if full {
        rotation
    } else {
        [0.0, 0.0, rotation[2], rotation[3]]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The two ids a record is built from: the viewer whose feed holds it, which
    /// the frame's arm has as `to`, and the other agent it owes something about,
    /// which is the requester on a rights door and the asker on a termination.
    const VIEWER: Uuid = Uuid::from_u128(0x972_0000_0000_0000_0000_0000_0000_0001);
    const OTHER: Uuid = Uuid::from_u128(0x972_0000_0000_0000_0000_0000_0000_0002);

    /// One rights door's post about [`OTHER`]: the notice 1037-1040 writes when
    /// 1034's bit moved, and the value 1044's (321) carries when 1043's gate did
    /// not close it.
    fn owed(notice: Option<OwedNotice>, rights: Option<i32>) -> ViewerOwed {
        ViewerOwed {
            other: OTHER,
            notice,
            rights,
            terminated: false,
        }
    }

    /// The packets that post builds, spelled out from the pin and not read off the
    /// record: the requester on the notice's one `AgentBlock` (1038-1040) and on
    /// the (321)'s `AgentData` (1044, which 13442 stamps on both circuits), and the
    /// friend on `Rights.AgentRelated` (1045).
    fn owed_packets(notice: Option<OwedNotice>, rights: Option<i32>) -> Vec<AvatarPacket> {
        let block = match notice {
            Some(OwedNotice::Online) => {
                Some(AvatarPacket::OnlineNotification(OnlineNotification {
                    agent_block: vec![online_notification::AgentBlock { agent_id: OTHER }],
                    omitted_trailing_blocks: 0,
                }))
            }
            Some(OwedNotice::Offline) => {
                Some(AvatarPacket::OfflineNotification(OfflineNotification {
                    agent_block: vec![offline_notification::AgentBlock { agent_id: OTHER }],
                    omitted_trailing_blocks: 0,
                }))
            }
            None => None,
        };
        let mut packets: Vec<AvatarPacket> = block.into_iter().collect();
        if let Some(rights) = rights {
            packets.push(AvatarPacket::ChangeUserRights(ChangeUserRights {
                agent_data: change_user_rights::AgentData { agent_id: OTHER },
                rights: vec![change_user_rights::Rights {
                    agent_related: VIEWER,
                    related_rights: rights,
                }],
                omitted_trailing_blocks: 0,
            }));
        }
        packets
    }
    #[test]
    fn a_standing_block_keeps_only_the_yaw() {
        let tilted = [0.1, 0.2, 0.3, 0.9];
        assert_eq!(block_rotation(tilted, false), [0.0, 0.0, 0.3, 0.9]);
        assert_eq!(block_rotation(tilted, true), tilted);
    }

    #[test]
    fn packets_past_the_bound_are_refused_and_the_rest_keep_their_order() {
        // The refused push below fires `region.avatar-packets`, and
        // `frame/tests/asset_transfer_replay.rs` measures that id's counter as a
        // delta around one of its own answers, so the two take the same lock.
        let _lock = crate::parcels::limits_lock();
        let mut packets = AvatarPackets::default();
        for id in 0..MAX_AVATAR_PACKETS as u32 {
            assert!(packets.push(AvatarPacket::Kill(vec![id])));
        }
        assert!(!packets.push(AvatarPacket::Kill(vec![u32::MAX])));
        let first = packets.take(1);
        assert_eq!(first, [AvatarPacket::Kill(vec![0])]);
        let taken = packets.take(usize::MAX);
        assert_eq!(taken.len(), MAX_AVATAR_PACKETS - 1);
        assert_eq!(taken[0], AvatarPacket::Kill(vec![1]));
        assert_eq!(
            taken[MAX_AVATAR_PACKETS - 2],
            AvatarPacket::Kill(vec![MAX_AVATAR_PACKETS as u32 - 1])
        );
        assert!(packets.is_empty());
    }

    #[test]
    fn a_standing_record_waits_for_the_drain_that_frees_room_for_it() {
        // Same lock as the case above, and for the same reason: the record below
        // fires `region.avatar-preserved`, and a counter is process-global while
        // these tests run in parallel.
        let _lock = crate::parcels::limits_lock();
        let mut packets = AvatarPackets::default();
        for id in 0..MAX_AVATAR_PACKETS as u32 - 1 {
            assert!(packets.push(AvatarPacket::Kill(vec![id])));
        }
        // One slot free, which is the review's own figure, and the notice and the
        // (321) a rights grant writes are two packets, so they do not fit it.
        assert!(!packets.push_owed(VIEWER, owed(Some(OwedNotice::Offline), Some(2))));
        assert_eq!(packets.queued(), MAX_AVATAR_PACKETS - 1);
        assert_eq!(packets.owed_records(), 1);
        // The bound's own drain, which leaves the room the record waits for and is
        // itself the build's first look: MAX-1, and the record's two packets are
        // not among them.
        assert_eq!(packets.take(usize::MAX).len(), MAX_AVATAR_PACKETS - 1);
        // The next drain builds the record, in the order 1035-1044 writes it.
        assert_eq!(
            packets.take(usize::MAX),
            owed_packets(Some(OwedNotice::Offline), Some(2))
        );
        assert!(packets.is_empty());
    }

    /// **A second rights change merges into the record the first grant stood.**
    /// The review's first FIX, read at the feed. The shape it replaced kept the
    /// refused batch as packets and a second batch replaced the first, so the
    /// (323) a revocation owed was erased by the grant that came after it and the
    /// viewer was left holding the requester online. A record overwrites a slot of
    /// the same fact and joins one of another, so the notice the revocation owed
    /// stands beside the (321) the grant moved to, and the pair the viewer is owed
    /// is the pin's own order rather than the last grant's alone.
    #[test]
    fn a_second_rights_change_merges_into_the_record_the_first_grant_stood() {
        let _lock = crate::parcels::limits_lock();
        let mut packets = AvatarPackets::default();
        for _ in 0..MAX_AVATAR_PACKETS {
            assert!(packets.push(AvatarPacket::Kill(vec![1])));
        }
        // 1 -> 0: CanSeeOnline moved and the new rights do not carry it, so
        // 1037-1040 writes the (323) and 1044's (321) carries 0. The queues are at
        // the bound, so the record stands.
        assert!(!packets.push_owed(VIEWER, owed(Some(OwedNotice::Offline), Some(0))));
        // 0 -> 2: bit 2 moved and bit 1 did not, so 1034's gate sends **no** notice
        // and only 1044's (321) carries 2. This is the review's own pair, and the
        // shape the review found **replaced** the whole refused batch here: the
        // (323) and the (321) at 0 both gone, and the viewer handed the (321) at 2
        // alone, which is how the recipient came to receive only the rights change.
        assert!(!packets.push_owed(VIEWER, owed(None, Some(2))));
        assert_eq!(packets.queued(), MAX_AVATAR_PACKETS);
        assert_eq!(packets.owed_records(), 1);
        // The bound's drain runs first: the queues are at the bound and the record
        // stands beside them holding no packet.
        assert_eq!(packets.take(usize::MAX).len(), MAX_AVATAR_PACKETS);
        // Then the record: the (323) the first grant owed and the (321) at the
        // value the second one moved to, in the pin's order.
        assert_eq!(
            packets.take(usize::MAX),
            owed_packets(Some(OwedNotice::Offline), Some(2)),
            "the notice the revocation owed survived the grant that came after it"
        );
        assert!(packets.is_empty());
    }

    /// **A rights-only record does not put the next grant's notice behind its
    /// rights.** The independent review of 2 January 2027, the second shape the
    /// merge rule left: the record kept a slot where the fact it already held
    /// stood, so a post whose rights slot was created first carried that slot's
    /// **position** into the next post and the notice 1037-1040 owes was appended
    /// behind the (321) 1044 moves to. The recipient read `ChangeUserRights` and
    /// then `SendAgentOffline`, which is 1044 before 1040.
    ///
    /// The pair is the review's own and it is a pair no grant alone produces:
    /// **1 → 3** moves bit 2 only, so 1034's gate sends no notice and the record
    /// holds a rights slot and nothing else; **3 → 2** then moves CanSeeOnline and
    /// the new rights do not carry it, so 1037-1040 writes the (323) beside 1044's
    /// (321) at 2. `FriendRights.CanSeeOnline` is 1.
    ///
    /// The order is read off [the recording](../../../fixtures/friends-rights/README.md)
    /// and not built here: `grant-here` is a real `LLClientView` raising
    /// `GrantUserRights` at a real `FriendsModule` at Pin10, and the friend's two
    /// rows are what 1037-1040 and 1043-1044 wrote in the order they ran. The
    /// feed is then held to those two names in that order, and [`owed_packets`]
    /// spells the same two packets out field by field so the values are the pin's
    /// too and not only their sequence.
    #[test]
    fn the_notice_a_later_grant_owes_outranks_the_rights_slot_already_held() {
        let _lock = crate::parcels::limits_lock();
        // The pin's own order for the pair, off the recording.
        let recording: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fixtures/friends-rights/observations.json"
        ))
        .expect("the friends-rights recording parses");
        assert_eq!(
            recording["revision"]
                .as_str()
                .expect("`revision` is a string"),
            "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
            "the recording was made at the pin [docs/REFERENCES.md] names"
        );
        let grant = recording["cases"]
            .as_array()
            .expect("`cases` is a list")
            .iter()
            .find(|case| case["case"].as_str() == Some("grant-here"))
            .expect("the recording holds `grant-here`");
        let written: Vec<String> = grant["verdict"]["sent"]
            .as_array()
            .expect("`verdict.sent` is a list")
            .iter()
            .filter_map(|row| row.as_str())
            .filter_map(|row| row.strip_prefix("friend:"))
            .map(str::to_owned)
            .collect();
        assert_eq!(
            written,
            ["OfflineNotification", "ChangeUserRights"],
            "the pin wrote 1040's notice before 1044's (321), which is the order \
             this case holds the feed to"
        );
        let mut packets = AvatarPackets::default();
        for id in 0..MAX_AVATAR_PACKETS as u32 {
            assert!(packets.push(AvatarPacket::Kill(vec![id])));
        }
        // 1 -> 3: the XOR is 2, CanSeeOnline did not move, so no notice and the
        // (321) carries 3. A record of one rights slot, standing because the
        // queues are at the bound.
        assert!(!packets.push_owed(VIEWER, owed(None, Some(3))));
        // 3 -> 2: the XOR is 1, CanSeeOnline moved and 2 does not carry it, so
        // 1037-1040 owes the (323) and 1044's (321) carries 2.
        assert!(!packets.push_owed(VIEWER, owed(Some(OwedNotice::Offline), Some(2))));
        assert_eq!(packets.queued(), MAX_AVATAR_PACKETS);
        assert_eq!(packets.owed_records(), 1);
        // The bound's own drain: MAX waiting and the record's two packets not
        // among them.
        assert_eq!(packets.take(usize::MAX).len(), MAX_AVATAR_PACKETS);
        // Then the record, in the order the pin wrote them and not the order the
        // slots were created in.
        let delivered = packets.take(usize::MAX);
        let names: Vec<&str> = delivered
            .iter()
            .map(|packet| match packet {
                AvatarPacket::OnlineNotification(_) => "OnlineNotification",
                AvatarPacket::OfflineNotification(_) => "OfflineNotification",
                AvatarPacket::ChangeUserRights(_) => "ChangeUserRights",
                AvatarPacket::TerminateFriendship(_) => "TerminateFriendship",
                other => panic!("the record built a packet it is not: {other:?}"),
            })
            .collect();
        assert_eq!(
            names, written,
            "the feed delivered the recording's two rows in the recording's order"
        );
        assert_eq!(
            delivered,
            owed_packets(Some(OwedNotice::Offline), Some(2)),
            "1040's notice before 1044's (321), whichever slot was created first"
        );
        assert!(packets.is_empty());
    }

    /// **A standing record takes no room out of the queues' share.** The bound's
    /// other direction, and the figure Q972's second FIX turned: the shape it
    /// replaced counted the refused batch beside the queues, so one slot free plus
    /// a two-packet record left the viewer owing 4,097 packets out of a bound of
    /// 4,096, and a one-packet answer arriving behind the record was measured
    /// against that figure and refused. A record holds no packet, so the answer is
    /// admitted, the queues reach the bound exactly, and the record stands.
    #[test]
    fn a_standing_record_takes_no_room_out_of_the_queues_share() {
        let _lock = crate::parcels::limits_lock();
        let mut packets = AvatarPackets::default();
        for id in 0..MAX_AVATAR_PACKETS as u32 - 1 {
            assert!(packets.push(AvatarPacket::Kill(vec![id])));
        }
        // One slot free and two packets, which is the figure the review's repro
        // refused on.
        assert!(!packets.push_owed(VIEWER, owed(Some(OwedNotice::Offline), Some(2))));
        // The transfer door's answer, one packet, arriving behind the record.
        // Measured against the queues alone it fits -- MAX-1 waiting and one slot
        // free -- and it is admitted, which is the figure that says the record
        // stands beside the bound and not inside it.
        assert!(packets.push_all(vec![AvatarPacket::Kill(vec![u32::MAX - 2])]));
        assert_eq!(packets.queued(), MAX_AVATAR_PACKETS);
        // The bound's own drain: MAX, and the record's two packets not among them.
        let taken = packets.take(usize::MAX);
        assert_eq!(taken.len(), MAX_AVATAR_PACKETS);
        assert_eq!(
            taken[MAX_AVATAR_PACKETS - 1],
            AvatarPacket::Kill(vec![u32::MAX - 2]),
            "the answer rode the drain the record did not block"
        );
        // The next drain builds the record.
        assert_eq!(
            packets.take(usize::MAX),
            owed_packets(Some(OwedNotice::Offline), Some(2))
        );
        assert!(packets.is_empty());
    }

    /// **The one-packet door is measured against the queues and not against the
    /// records.** The door every frame push, kill, coarse list and terse packet
    /// goes through, arriving behind a record the bound had no room to build. The
    /// shape Q972's second FIX replaced measured this door against what the viewer
    /// was owed in both places, so the record's two packets took their width out of
    /// the queues' share and the packet was refused at MAX-1 waiting; measured
    /// against the queues alone it is admitted and the queues reach the bound
    /// exactly. The refusal at the bound is the record's own next problem and not
    /// this door's.
    #[test]
    fn the_one_packet_door_is_measured_against_the_queues_and_not_the_records() {
        let _lock = crate::parcels::limits_lock();
        let mut packets = AvatarPackets::default();
        for id in 0..MAX_AVATAR_PACKETS as u32 - 1 {
            assert!(packets.push(AvatarPacket::Kill(vec![id])));
        }
        // MAX-1 waiting and one slot free, and the notice and the (321) a rights
        // grant writes are two packets, so the record stands.
        assert!(!packets.push_owed(VIEWER, owed(Some(OwedNotice::Offline), Some(2))));
        // Now the one-packet door, arriving behind the record. It takes the slot
        // the record could not have: MAX waiting and no packet past it.
        assert!(packets.push(AvatarPacket::Kill(vec![u32::MAX - 2])));
        assert_eq!(packets.queued(), MAX_AVATAR_PACKETS);
        assert_eq!(packets.owed_records(), 1);
        // The bound's own drain: MAX, and the record's two packets not among them.
        assert_eq!(packets.take(usize::MAX).len(), MAX_AVATAR_PACKETS);
        // The next drain builds the record, so a record behind a full queue is
        // served by the drain that empties it and not lost with it.
        assert_eq!(
            packets.take(usize::MAX),
            owed_packets(Some(OwedNotice::Offline), Some(2))
        );
        assert!(packets.is_empty());
    }

    /// **A feed that never drains holds the bound.** The review's second FIX, read
    /// against the bound instead of against the divergence the cases above name: a
    /// record the bound has no room to build **stands**, and the shape it replaced
    /// retained the refused batch as packets and counted them beside the queues, so
    /// a viewer whose circuit never read owed 4,097 packets out of a bound of 4,096
    /// and a checked-in assertion expected the figure. A record holds no packet, so
    /// what such a viewer holds is the queues' own figure and nothing added beside
    /// it -- and the record is not lost with it.
    #[test]
    fn a_feed_that_never_drains_holds_the_bound() {
        let _lock = crate::parcels::limits_lock();
        let mut packets = AvatarPackets::default();
        for id in 0..MAX_AVATAR_PACKETS as u32 - 1 {
            assert!(packets.push(AvatarPacket::Kill(vec![id])));
        }
        // One slot free, which is the review's own figure, and the notice and the
        // (321) a rights grant writes do not fit it.
        assert!(!packets.push_owed(VIEWER, owed(Some(OwedNotice::Offline), Some(2))));
        // Nothing has drained, so nothing has been built: the queues hold their own
        // figure and the record stands beside them holding no packet.
        assert_eq!(packets.owed_records(), 1);
        assert!(
            packets.queued() <= MAX_AVATAR_PACKETS,
            "4,096 is the bound and a viewer who never drains holds {} of them",
            packets.queued()
        );
        assert_eq!(packets.queued(), MAX_AVATAR_PACKETS - 1);
        // And the record is not lost with it: the circuit reads at last, gets the
        // MAX-1 the queues held and then the record's two packets, once.
        assert_eq!(packets.take(usize::MAX).len(), MAX_AVATAR_PACKETS - 1);
        assert_eq!(
            packets.take(usize::MAX),
            owed_packets(Some(OwedNotice::Offline), Some(2))
        );
        assert!(packets.is_empty());
    }

    /// **The records' own cap.** A record is state and not packets, so the bound on
    /// the number of them is a bound of its own -- `MAX_OWED_AGENTS`, which is
    /// `friends.rows`'s own figure -- and the only case that reaches it is a circuit
    /// that never drains again: every record stands and the queues beside them stay
    /// full. The 4,097th post about a pair the feed is not already owed is refused
    /// on `region.avatar-preserved`, and a fact about a pair a record **does** stand
    /// for merges into it and costs no record.
    #[test]
    fn the_records_own_cap_refuses_the_record_past_it() {
        let _lock = crate::parcels::limits_lock();
        let mut packets = AvatarPackets::default();
        for id in 0..MAX_AVATAR_PACKETS as u32 {
            assert!(packets.push(AvatarPacket::Kill(vec![id])));
        }
        // 4,096 pairs, each a termination and nothing else, so each record is one
        // slot and none of them fits the bound's queues: every one stands.
        for index in 0..MAX_OWED_AGENTS {
            assert!(
                !packets.push_owed(
                    VIEWER,
                    ViewerOwed {
                        other: Uuid::from_u128(u128::from(index as u32) + 1),
                        notice: None,
                        rights: None,
                        terminated: true,
                    }
                ),
                "record {index} of {MAX_OWED_AGENTS} stands rather than fitting the bound"
            );
        }
        assert_eq!(packets.owed_records(), MAX_OWED_AGENTS);
        // The 4,097th pair takes a record the cap does not have.
        assert!(!packets.push_owed(
            VIEWER,
            ViewerOwed {
                other: Uuid::from_u128(MAX_OWED_AGENTS as u128 + 1),
                notice: None,
                rights: None,
                terminated: true,
            }
        ));
        // A fact about a pair the feed **is** already owed merges into the record
        // that stands and costs none, which is the case the cap exists not to
        // refuse: the notice 1040 writes joins behind the (300) 1018 wrote.
        assert!(!packets.push_owed(
            VIEWER,
            ViewerOwed {
                other: Uuid::from_u128(7),
                notice: Some(OwedNotice::Offline),
                rights: None,
                terminated: true,
            }
        ));
        assert_eq!(
            packets.owed_records(),
            MAX_OWED_AGENTS,
            "the cap refused the 4,097th record, the merge took none, and the 4,096 \
             that stand are the 4,096"
        );
        assert_eq!(packets.queued(), MAX_AVATAR_PACKETS);
    }

    /// **A drain with no room builds nothing.** The independent review of
    /// 2 January 2027, on the work a door does and not on the answer it gives:
    /// both doors measured a record's fit **after** they had built its packets,
    /// so every drain that found no room built every standing record's packets
    /// and threw them away. [`AvatarPackets::offer_owed`] runs at the top of `take_on`,
    /// the circuit asks one packet at a time (`circuit.rs` 6225), and the retry
    /// visits every pending friend on each of those asks.
    ///
    /// The witness is the count and not the answer: a build refused leaves no
    /// trace in the queues, in the records or in a refusal, because a refusal
    /// there is wrong by exactly what the build cost, so the drain's own result
    /// is the same either way, on either door, and only [`AvatarPackets::builds`]
    /// can see it.
    #[test]
    fn a_drain_with_no_room_builds_no_packet() {
        let _lock = crate::parcels::limits_lock();
        let mut packets = AvatarPackets::default();
        for id in 0..MAX_AVATAR_PACKETS as u32 {
            assert!(packets.push(AvatarPacket::Kill(vec![id])));
        }
        // The review's own figure: the bound's 4,096 records, each a notice and a
        // (321), and none of them fits the bound's own queues.
        for index in 0..MAX_OWED_AGENTS {
            assert!(!packets.push_owed(
                VIEWER,
                ViewerOwed {
                    other: Uuid::from_u128(index as u128 + 1),
                    notice: Some(OwedNotice::Offline),
                    rights: Some(2),
                    terminated: false,
                }
            ));
        }
        assert_eq!(packets.owed_records(), MAX_OWED_AGENTS);
        assert_eq!(packets.queued(), MAX_AVATAR_PACKETS);
        // The staged figure is held and not only the delta below, because the
        // review's second FIX reaches two doors and a delta can witness one of
        // them: a `push_owed` that built before it measured would leave `staged`
        // at 8,192 and the ask's delta at zero, and every assertion in the case
        // would stay green over the half of the FIX this one was written for.
        assert_eq!(packets.builds(), 0);
        // The drain's own baseline: what the staging itself built.
        let staged = packets.builds();
        // One category ask, which is the circuit's own one-packet request.
        assert_eq!(packets.take_on(PacketCategory::Task, 1).len(), 1);
        assert_eq!(
            packets.builds().saturating_sub(staged),
            0,
            "the ask found no room for any record and rebuilt all {} of them \
             anyway",
            MAX_OWED_AGENTS * 2
        );
        assert_eq!(packets.owed_records(), MAX_OWED_AGENTS);
    }

    fn coarse(you: i16) -> AvatarPacket {
        AvatarPacket::Coarse(CoarseLocations {
            locations: Vec::new(),
            you,
            prey: -1,
            agents: Vec::new(),
        })
    }

    #[test]
    fn a_waiting_minimap_update_is_replaced_only_at_the_back() {
        let mut packets = AvatarPackets::default();
        assert!(packets.push(coarse(0)));
        assert!(packets.push(coarse(1)));
        assert!(packets.push(AvatarPacket::Kill(vec![7])));
        assert!(packets.push(coarse(2)));
        assert_eq!(
            packets.take(usize::MAX),
            [coarse(1), AvatarPacket::Kill(vec![7]), coarse(2)]
        );
    }
    /// One ask reaches one queue, and the bound counts all three together.
    ///
    /// The pin services its three outboxes independently (`LLUDPClient.cs`
    /// 528-540, the queues themselves at 519), and the circuit asks the feed one
    /// category at a time. So a chunk of a transfer waiting on its own queue must
    /// not be the only thing an ask for the task category reaches, and an ask for
    /// the asset category must not be answered by a task packet queued ahead of
    /// it: either way one category's backlog holds the others' admission, which
    /// is what Q939's finding found on a 180,000-byte answer (Q884's hold is
    /// per category for the same reason).
    #[test]
    fn an_ask_for_one_category_reaches_only_that_queue() {
        let mut chunk = ferroan_protocol::msgs::TransferPacket::default();
        chunk.transfer_data.data = vec![7; 600];
        let chunk = AvatarPacket::TransferPacket(Box::new(chunk));
        let mut packets = AvatarPackets::default();
        assert!(packets.push(AvatarPacket::Health(1.0)));
        assert!(packets.push(chunk.clone()));
        assert!(packets.push(AvatarPacket::Health(2.0)));
        assert_eq!(
            packets.queued(),
            3,
            "the bound counts the three queues together and not three times over"
        );

        assert_eq!(
            packets.take_on(PacketCategory::Task, 1),
            [AvatarPacket::Health(1.0)],
            "the task ask reaches the task queue's head and not the chunk behind it"
        );
        assert_eq!(
            packets.take_on(PacketCategory::Asset, 1),
            [chunk],
            "and the asset ask reaches the chunk without spending the task queue"
        );
        assert_eq!(
            packets.take_on(PacketCategory::Task, 1),
            [AvatarPacket::Health(2.0)],
            "the second task packet is still there, in the order it was queued"
        );
        assert!(
            packets.take_on(PacketCategory::Land, 1).is_empty(),
            "a category with nothing queued answers empty rather than reaching \
             into another"
        );
        assert!(packets.is_empty());
    }

    /// **The category door offers the records, and a record's packets land on the
    /// task queue whatever category was asked.** The circuit asks the feed one
    /// category at a time, so `take_on` is the drain a standing record waits for in
    /// production and not only `take`'s: the cases above read the feed through
    /// `take`, and deleting the offer from `take_on` alone would leave all of them
    /// green while the claim in that method's own header went unwitnessed.
    ///
    /// Every packet a record builds is on task, because all four friendship packets
    /// are (`PacketCategory::of`), so the legs below are an **asset** ask and a
    /// **land** ask that answer empty with the record standing, and a task ask that
    /// answers the record **behind** the task queue's own backlog, which is the
    /// order the pin wrote them in.
    #[test]
    fn the_category_door_offers_the_records_into_the_task_queue_whatever_it_asks() {
        // The refused `push_owed` below fires `region.avatar-preserved`, and a
        // counter is process-global while these tests run in parallel, so the case
        // takes the same lock the five above do.
        let _lock = crate::parcels::limits_lock();
        let mut packets = AvatarPackets::default();
        for id in 0..MAX_AVATAR_PACKETS as u32 - 1 {
            assert!(packets.push(AvatarPacket::Kill(vec![id])));
        }
        // One slot free and two packets, which is the figure the review's repro
        // refused on.
        assert!(!packets.push_owed(VIEWER, owed(Some(OwedNotice::Offline), Some(2))));
        assert_eq!(packets.queued(), MAX_AVATAR_PACKETS - 1);
        assert_eq!(packets.owed_records(), 1);

        // Still short on both asks, so the offer looks and leaves the record
        // standing: neither ask answers a packet and neither figure moves. A
        // `take_on` with no offer at its top answers this leg the same way, which is
        // why the legs below are the ones that witness it.
        assert!(
            packets
                .take_on(PacketCategory::Asset, usize::MAX)
                .is_empty(),
            "a still-short room leaves the record standing"
        );
        assert!(
            packets.take_on(PacketCategory::Land, usize::MAX).is_empty(),
            "a record holds no packet on the queue being asked"
        );
        assert_eq!(packets.queued(), MAX_AVATAR_PACKETS - 1);
        assert_eq!(packets.owed_records(), 1);

        // The task ask, which is the drain that frees the room: MAX-2 of the MAX-1
        // waiting, leaving one packet and the record beside it.
        assert_eq!(
            packets
                .take_on(PacketCategory::Task, MAX_AVATAR_PACKETS - 2)
                .len(),
            MAX_AVATAR_PACKETS - 2,
            "the ask reaches its own queue and not the record"
        );
        assert_eq!(packets.queued(), 1);
        assert_eq!(packets.owed_records(), 1);

        // Room for the record now, so the offer runs on the **asset** ask and its
        // packets land on the task queue behind the packet still waiting there and
        // not on the queue being asked: this ask answers empty and the task ask
        // below answers all three.
        assert!(
            packets
                .take_on(PacketCategory::Asset, usize::MAX)
                .is_empty(),
            "the offer ran on the asset ask and the record's packets are not on asset"
        );
        assert_eq!(packets.queued(), 3);
        let mut expected = vec![AvatarPacket::Kill(vec![MAX_AVATAR_PACKETS as u32 - 2])];
        expected.extend(owed_packets(Some(OwedNotice::Offline), Some(2)));
        assert_eq!(
            packets.take_on(PacketCategory::Task, usize::MAX),
            expected,
            "the record is behind the backlog the offer put it into"
        );
        assert!(packets.is_empty());
    }

    /// The upload's answer is queued on the asset category, and a task ask is not
    /// answered by it (Q931).
    ///
    /// [`PacketCategory::of`] is the scene's half of the reading the circuit makes
    /// again when it picks an outbox, and 6044's `Asset` is the one line no other
    /// test in the item feeds through a queue: with the arm deleted the packet
    /// lands in the task queue, an ask for the asset category answers empty and an
    /// ask for the task category answers with it, and every other test in the
    /// crate still passes. This one does not. It reaches the answer through
    /// `push`'s own call to `of` at 1122 and not by calling `of` and asserting on
    /// the answer alone.
    ///
    /// The message's fields are the template's defaults and are not what this
    /// witnesses; the circuit's two (334) tests hold the bytes.
    #[test]
    fn the_upload_answer_is_queued_on_the_asset_category() {
        let answer = AvatarPacket::AssetUploadComplete(
            ferroan_protocol::msgs::AssetUploadComplete::default(),
        );
        let mut packets = AvatarPackets::default();
        assert!(packets.push(AvatarPacket::Health(1.0)));
        assert!(packets.push(answer));

        let asset = packets.take_on(PacketCategory::Asset, 1);
        assert_eq!(
            asset.len(),
            1,
            "the asset ask reaches the upload's answer, which 6044 writes on the \
             `Asset` category and not on the task outbox the eight deviations ride"
        );
        assert!(
            matches!(asset[0], AvatarPacket::AssetUploadComplete(_)),
            "and it is the answer and not the health packet queued ahead of it: {asset:?}"
        );
        assert_eq!(
            packets.take_on(PacketCategory::Task, 1),
            [AvatarPacket::Health(1.0)],
            "the task ask reaches the health packet; with the arm deleted this is \
             the answer and the asset ask above answers empty"
        );
        assert!(packets.is_empty());
    }

    /// Whether `camera_normal` takes the dividing branch the fixture recorded.
    fn divides_on_this_host() -> bool {
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        {
            std::is_x86_feature_detected!("sse4.1")
        }
        #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
        {
            false
        }
    }

    /// Distance in units in the last place between two finite floats.
    fn ulps(a: u32, b: u32) -> u32 {
        let key = |bits: u32| {
            if bits & 0x8000_0000 == 0 {
                i64::from(bits)
            } else {
                -i64::from(bits & 0x7fff_ffff)
            }
        };
        key(a).abs_diff(key(b)).try_into().unwrap_or(u32::MAX)
    }

    /// Pin9 `checkCameraCollision` and `RayCastCameraCallback` driven step by
    /// step by the file oracle. Part 42 is solid, part 43 is volume detect,
    /// the presence is local 7.
    ///
    /// The fixture was recorded on x86-64, where OpenMetaverse's
    /// `Vector3.Normalize` takes its `Sse41.IsSupported` branch and divides.
    /// Each ray, and on such a host each plane, matches bit for bit. On other
    /// hosts (aarch64 macOS in CI) .NET multiplies by the reciprocal square
    /// root instead (`Vector3.cs` `Normalize` else branch), so the plane
    /// normal may move by one unit in the last place and the plane distance
    /// by a few.
    #[test]
    fn camera_checks_match_the_pinned_presence() {
        let plane_ulps = if divides_on_this_host() { 0 } else { 8 };
        let text = include_str!("../../../fixtures/jolt-file/camera/rays.txt");
        let hex = |t: &str| u32::from_str_radix(t, 16).unwrap();
        let vec3 = |t: &[&str]| [hex(t[0]), hex(t[1]), hex(t[2])];
        struct Step<'a> {
            input: Vec<&'a str>,
            rays: Vec<[u32; 7]>,
            reply: Option<Vec<&'a str>>,
            planes: Vec<[u32; 4]>,
        }
        let mut steps: Vec<Step> = Vec::new();
        for line in text.lines() {
            let t: Vec<&str> = line.split(' ').collect();
            match t[0] {
                "check" => steps.push(Step {
                    input: t,
                    rays: Vec::new(),
                    reply: None,
                    planes: Vec::new(),
                }),
                "check_cast" => {
                    let step = steps.last_mut().unwrap();
                    let o = vec3(&t[2..5]);
                    let d = vec3(&t[6..9]);
                    step.rays
                        .push([o[0], o[1], o[2], d[0], d[1], d[2], hex(t[10])]);
                }
                "check_reply" => steps.last_mut().unwrap().reply = Some(t),
                "check_plane" => {
                    let step = steps.last_mut().unwrap();
                    step.planes
                        .push([hex(t[1]), hex(t[2]), hex(t[3]), hex(t[4])]);
                }
                _ => {}
            }
        }
        assert_eq!(steps.len(), 17);
        let mut camera = CameraConstraint::default();
        let mut casts = 0;
        let mut sent = 0;
        for Step {
            input,
            rays,
            reply,
            planes,
        } in steps
        {
            let name = input[1];
            let f = |t: &[&str]| vec3(t).map(f32::from_bits);
            let mouse_look = input[3] == "1";
            let seated = input[5] != "0";
            let position = f(&input[7..10]);
            let at = f(&input[11..14]);
            let mut got_rays = Vec::new();
            let mut got_planes = Vec::new();
            match camera.check(true, mouse_look, seated, position, at) {
                CameraCheck::Idle => {}
                CameraCheck::Plane(plane) => got_planes.push(plane.map(f32::to_bits)),
                CameraCheck::Cast(ray) => {
                    let o = ray.origin.map(f32::to_bits);
                    let d = ray.direction.map(f32::to_bits);
                    got_rays.push([o[0], o[1], o[2], d[0], d[1], d[2], ray.length.to_bits()]);
                }
            }
            if let Some(t) = reply {
                let id: u32 = t[4].parse().unwrap();
                let answer = ferroan_physics::CameraReply {
                    hit: t[2] == "1",
                    position_bits: vec3(&t[6..9]),
                    id,
                    depth_bits: 3.0f32.to_bits(),
                    normal_bits: vec3(&t[10..13]),
                };
                if let Some(plane) = camera.callback(answer, 7, id == 42) {
                    got_planes.push(plane.map(f32::to_bits));
                }
            }
            casts += rays.len();
            sent += planes.len();
            assert_eq!(got_rays, rays, "{name} ray");
            assert_eq!(got_planes.len(), planes.len(), "{name} planes");
            for (got, want) in got_planes.iter().zip(&planes) {
                let close = got
                    .iter()
                    .zip(want)
                    .all(|(&g, &w)| ulps(g, w) <= plane_ulps);
                assert!(close, "{name} planes: {got:?} against {want:?}");
            }
        }
        assert!(casts >= 8 && sent >= 8, "{casts} casts, {sent} planes");
    }
}
