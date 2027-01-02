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
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (ProcessEntityUpdates' terse packets, HandleQueueEmpty, HandleHasUpdates,
//      SendKillObject, SendCoarseLocationUpdate's header, SendAnimations,
//      SendAlertMessage, SendTerminateFriend, SendChangeUserRights,
//      SendAgentOnline, SendAgentOffline)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPClient.cs
//     (DequeueOutgoing's empty categories, BeginFireQueueEmpty,
//      GetCatBytesCanSend)
//   KanikaBreed/OpenSim-Tranquillity @ c401bceecd1684832ae8ba86a31b5ee01a4ded7b
// CameraConstraint follows LLClientView.cs 6965–6974 at 41f18f983bb2bfc82e033fed410d361ba57d5aa4.
// The four friendship variants follow LLClientView.cs SendTerminateFriend
// 4167-4174, SendChangeUserRights 13438-13452, SendAgentOnline 3446-3462 and
// SendAgentOffline 3464-3478 at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! One viewer's entity updates, as the circuit sees them. The region fills
//! the feed. When Task asks for more, the circuit takes full prim updates and
//! avatar terse blocks, charging their separate estimated list and block sizes.
//! A negotiated material override follows those packets, unencoded, and is not
//! charged against that estimate.
//!
//! C# asks when the task outbox holds fewer than five packets and the feed
//! has updates, at most every 20 ms, with a budget of what the task bucket
//! drips in 30 ms. The packets are reliable and zero-coded on the task
//! category ("zero code is not as spec").
//!
//! Other avatars' full updates, appearances, animations and kills do not
//! wait for that: C# writes them straight onto the task outbox
//! (`SendEntityFullUpdateImmediate`, `SendAppearance`, `SendAnimations`,
//! `SendKillObject`).
//! The minimap dots (`SendCoarseLocationUpdate`) go the same way, unreliable.
//! The circuit queues them, in order, on every pass.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ferroan_llsd::{Llsd, to_xml_spaced};
use ferroan_protocol::msgs::improved_terse_object_update::{ObjectData, RegionData};
use ferroan_protocol::msgs::{
    AgentAlertMessage, AlertMessage, AvatarAnimation, AvatarAppearance, AvatarSitResponse,
    CameraConstraint, CoarseLocationUpdate, EconomyData, ImprovedInstantMessage,
    ImprovedTerseObjectUpdate, KillObject, MoneyBalanceReply, ObjectUpdate, ParcelAccessListReply,
    ParcelDwellReply, PayPriceReply, SoundTrigger, avatar_animation, kill_object,
};
use ferroan_protocol::str_field;
use glam::Vec3;
use tokio::sync::Notify;

/// The avatar `ObjectData.Data` length (`CreateAvatartImprovedTerseBlock`).
pub const AVATAR_TERSE_LEN: usize = 60;

/// `LLUDPClient.MIN_CALLBACK_MS`.
pub(crate) const QUEUE_EMPTY_INTERVAL: Duration = Duration::from_millis(20);
/// `HandleQueueEmpty` asks for what the task bucket sends in this time.
pub(crate) const QUEUE_EMPTY_MS: i32 = 30;
/// `DequeueOutgoing` reports a category empty below this many packets.
pub(crate) const QUEUE_EMPTY_BELOW: usize = 5;

/// `LLUDPServer.MAXPAYLOAD`.
const MAX_PAYLOAD: usize = 1200;
/// Header, region data and the block count in front of the first block.
const FIRST_BLOCK_AT: usize = 18;
/// Size byte, block and the empty texture entry.
const AVATAR_BLOCK_BYTES: usize = 1 + AVATAR_TERSE_LEN + 2;

/// `SendKillObject` puts at most this many ids in one packet.
const KILLS_PER_PACKET: usize = 200;

/// One packet C# writes straight onto the task outbox.
#[derive(Clone, Debug, PartialEq)]
pub enum AvatarPacket {
    /// `SendEntityFullUpdateImmediate`: reliable and zero-coded.
    Full(ObjectUpdate),
    /// `SendAppearance`: reliable and zero-coded.
    Appearance(AvatarAppearance),
    /// `SendKillObject`: reliable, not zero-coded.
    Kill(KillObject),
    /// `SendAnimations`: reliable, not zero-coded.
    Animation(AvatarAnimation),
    /// `SendCameraConstraint`: reliable, zero-coded task packet.
    CameraConstraint(CameraConstraint),
    /// `SendCoarseLocationUpdate`: unreliable, not zero-coded.
    Coarse(CoarseLocationUpdate),
    /// `SendAlertMessage`: reliable, not zero-coded. `AlertInfo` is empty and
    /// `AgentInfo` is omitted, matching the template Pin8 encodes.
    Alert(AlertMessage),
    /// `SendAgentAlertMessage`: reliable, not zero-coded, queued on the task
    /// category (`LLClientView.cs` 3232–3243). The message carries the
    /// receiving viewer's own agent id.
    AgentAlert(AgentAlertMessage),
    /// `SendSimStats`: `SendUDPPacket` on the task category, unreliable and
    /// not zero-coded (`LLClientView.cs` 6126–6170).
    SimStats(Box<ferroan_protocol::msgs::SimStats>),
    /// `SendInventoryItemCreateUpdate` (Q213): one copied item's reply, the
    /// packet class reliable and zero-coded. C# writes it on the `Asset`
    /// throttle category; Ferroan's circuit carries it with the other avatar
    /// packets on the task outbox (docs/found/Q213.md).
    CreateUpdate(Box<ferroan_protocol::msgs::UpdateCreateInventoryItem>),
    /// `SendBulkUpdateInventory`'s folder packet (Q683): one packet of the
    /// walk `LLClientView.SendBulkUpdateInventoryFolder` runs over a folder
    /// `load iar` placed. C# writes it on the `Asset` throttle category;
    /// Ferroan's circuit carries it with the other avatar packets on the
    /// task outbox, the Q213 deviation (docs/found/Q683.md).
    BulkUpdate(Box<ferroan_protocol::msgs::BulkUpdateInventory>),
    /// `SendEconomyData` (Q614): the money module's answer to an
    /// `EconomyDataRequest`. `LLClientView.SendEconomyData` sets the reliable
    /// flag; the packet class is zero-coded (3062–3088).
    EconomyData(EconomyData),
    /// `SendMoneyBalance` (Q614): the money module's balance reply, zero-coded
    /// and reliable (`LLClientView.cs` 2320–2338).
    MoneyBalanceReply(MoneyBalanceReply),
    /// `SendInstantMessage` (Q625): the rewritten offer a recipient in the
    /// region is sent once the copy is in their inventory
    /// (`InventoryTransferModule.cs` 250-257). C# builds this packet by hand
    /// from a fixed header that carries `MSG_RELIABLE` and leaves the zero
    /// coding off, so the message is reliable and **not** zero-coded even
    /// though the template marks it zerocoded (`LLClientView.cs` 1160-1165, and
    /// the captured server datagram in `fixtures/trailing/`).
    InstantMessage(Box<ferroan_protocol::msgs::ImprovedInstantMessage>),
    /// `SendPayPrice` (Q615): the money module's pay price reply. The packet
    /// class defaults the reliable flag on and the template leaves it
    /// unencoded, so the circuit writes it reliable and not zero-coded
    /// (`LLClientView.cs` 2339–2371).
    PayPriceReply(PayPriceReply),
    /// `SendAvatarProperties` (Q921): the (171) a viewer that asked about a
    /// resident gets, built by the region for that viewer's own agent id and
    /// riding the frame's feed. `LLClientView.SendAvatarProperties`
    /// (3380-3397) writes it with `SendPacketData` on the `Task` category, so
    /// it is reliable; the packet class is zero-coded, which `encode_payload`
    /// gives from the template. A second viewer waiting on the same avatar gets
    /// the same packet through the same door
    /// (`UserProfileModule.ProcessRequest` 200-215).
    AvatarPropertiesReply(Box<ferroan_protocol::msgs::AvatarPropertiesReply>),
    /// `SendAvatarInterestsReply` (Q921): the (172) that follows the (171) in
    /// the pin's order, `UserProfileModule.cs` 186-189 and 205-207. The same
    /// category, the same coding and the same ready-built packet as the one
    /// above; the circuit writes the pair in this order and never one alone.
    AvatarInterestsReply(Box<ferroan_protocol::msgs::AvatarInterestsReply>),
    /// `SendRegionInfoToEstateMenu` (Q616a): the region's live estate and
    /// region-settings state for this client. C# writes it with `OutPacket` on
    /// the `Task` category (`LLClientView.cs` 6676), so it is reliable and, as
    /// the template marks 142, zero-coded. The frame builds the packet and
    /// leaves `AgentData.SessionID` nil; this side stamps the circuit's own
    /// session, which is what `SessionId` is.
    RegionInfo(Box<ferroan_protocol::msgs::RegionInfo>),
    /// `SendEstateCovenantInformation` (Q724): the `EstateCovenantReply` (204)
    /// the (203) request answers, already built by the frame from the live
    /// model. C# writes it with `OutPacket` on the `Task` category
    /// (`LLClientView.cs` 6688), so it is reliable and, as the template marks
    /// 204 `Unencoded` and the packet class leaves `Zerocoded` off, plain.
    /// Unlike `RegionInfo` it carries no `AgentData`, so there is no session
    /// for the circuit to stamp.
    EstateCovenantReply(Box<ferroan_protocol::msgs::EstateCovenantReply>),
    /// `SendTelehubInfo` (Q743): the `TelehubInfo` (Low 10) the telehub
    /// floater's command answers, built by the frame from the installed
    /// `RegionSettings.TelehubObject` and its spawn points
    /// (`EstateManagementModule.cs` 2413–2443 over `LLClientView.cs`
    /// 6727–6742). C# writes it with `OutPacket` on the `Task` category
    /// (`LLClientView.cs` 6741), so it is reliable and, as the template marks
    /// it `Unencoded` and the packet class leaves `Zerocoded` off, plain — the
    /// same two rules `EstateCovenantReply` above rides. Like that packet it
    /// carries no `AgentData`, so there is no session for the circuit to stamp.
    /// The spawn points ride as `sp.GetLocation(Vector3.Zero,
    /// Quaternion.Identity)` (2426), the direction and distance turned by
    /// nothing, not as region coordinates.
    TelehubInfo(Box<ferroan_protocol::msgs::TelehubInfo>),
    /// `SendEstateList` (Q617): one chunk of the `setaccess` estate access
    /// list reply — the manager list the estate delta commits. C# writes it
    /// with `OutPacket` on the `Task` category (`LLClientView.cs`
    /// 6562–6563), so it is reliable and, as the template marks 260,
    /// zero-coded. The frame builds the packet and leaves `AgentData.SessionID`
    /// nil; this side stamps the circuit's own session, which is what
    /// `SessionId` is.
    EstateAccessList(Box<ferroan_protocol::msgs::EstateOwnerMessage>),
    /// `SendEstateExperiences` (Q720): the whole `setexperience` reply — the
    /// estate's three Experience lists in one packet, never chunked. C# writes
    /// it with `OutPacket` on the `Task` category (`LLClientView.cs`
    /// 6617–6618), so it is reliable and, as the template marks 260,
    /// zero-coded. The frame builds the packet and leaves `AgentData.SessionID`
    /// nil; this side stamps the circuit's own session, which is what
    /// `SessionId` is.
    EstateExperienceList(Box<ferroan_protocol::msgs::EstateOwnerMessage>),
    /// `SendRegionHandshake` (Q621): the region handshake the estate terrain
    /// write resends to every open client, built by the region's installed
    /// builder for this viewer and carrying that viewer's post-write terrain.
    /// C# writes it with `SendUDPPacket` on the `Unknown` category
    /// (`LLClientView.cs` 1049), a category this circuit does not model, so
    /// the task outbox carries it as it carries `CreateUpdate` above
    /// (docs/found/Q213.md, docs/found/Q683.md). The packet class is reliable
    /// and the template marks it zero-coded, so `encode_payload` gives the
    /// same bytes the login send writes. Unlike `RegionInfo` it carries no
    /// `AgentData`, so there is no session for the circuit to stamp.
    RegionHandshake(Box<ferroan_protocol::msgs::RegionHandshake>),
    /// `SendHealth` (Q572): the health the heal tick, `setHealthWithUpdate` and
    /// the damage door hand the presence's own viewer. Reliable, and zero-coded
    /// as the template declares it (`LLClientView.cs` 3439–3445).
    Health(f32),
    /// `SendSitResponse` (Q198a): the sit response the frame builds for a viewer
    /// that asked to sit. `LLClientView.SendSitResponse` (3498–3512) writes it on
    /// the task throttle; the packet class is zero-coded and trusted.
    SitResponse(AvatarSitResponse),
    /// `SendBlueBoxMessage` (Q711): the money module's buy refusal. The pin
    /// hand-builds the packet with a header that sets the reliable flag only —
    /// "not doing spec zeroencode on this" (`LLClientView.cs` 1160–1165) — so
    /// the circuit overrides the template's zerocoding to plain.
    BlueBox(ImprovedInstantMessage),
    /// `SendInventoryUpdate`'s `InventoryDescendents` packet (Q711): the buy
    /// worker's folder read-back, addressed to the buyer. Reliable and
    /// zero-coded as the template declares it (`LLClientView.cs` 2432–2495).
    Descendents(Box<ferroan_protocol::msgs::InventoryDescendents>),
    /// `SendParcelOverlay` (Q647): one 1024-cell chunk of the region's parcel
    /// map for this recipient, `LandManagementModule.SendParcelOverlay`
    /// (1429+). C# writes it on the task category as a reliable, zero-coded
    /// `ParcelOverlay`; the circuit encodes the chunk the way the arrival
    /// path stages its copies.
    ParcelOverlay { sequence_id: i32, data: Vec<u8> },
    /// `SendParcelDwellReply` (Q654): the frame's dwell answer to this
    /// viewer's `ParcelDwellRequest`, built with the recipient's own agent
    /// id. C# writes it on the land category as a reliable, not zero-coded
    /// `ParcelDwellReply` (`LLClientView.cs` 4437-4450, template 219
    /// `Trusted Unencoded`); the circuit encodes it from the land bucket.
    ParcelDwellReply(ParcelDwellReply),
    /// `SendParcelInfo` (Q701b): the `ParcelInfoReply` the frame's
    /// `ParcelInfoRequest` handler answers with, already built. C# writes it
    /// on the land category as a reliable, zero-coded packet; the circuit
    /// carries it on the task outbox the way `ParcelOverlay` does.
    ParcelInfoReply(Box<ferroan_protocol::msgs::ParcelInfoReply>),
    /// `SendForceClientSelectObjects` (Q705): one chunk of the local ids a
    /// parcel selection forces onto this viewer, `LLClientView.cs`
    /// 6920-6962. C# writes it on the task category, reliable: the pin sets
    /// only `ResetList`, `Data` and `Header.Zerocoded` (6959) and never clears
    /// the reliable bit the constructed header carries. The circuit zero-codes
    /// it and `build_raw` clears the flag when coding does not help, as
    /// `SendPacketData` does (`LLUDPServer.cs` 774-783).
    ForceObjectSelect {
        reset_list: bool,
        local_ids: Vec<u32>,
    },
    /// `SendTriggeredSound` (`LLClientView.cs` 3327–3339): `OutPacket` on the
    /// task category. The generated `SoundTriggerPacket` sets
    /// `Header.Reliable` and leaves `Zerocoded` clear, so this is reliable and
    /// not zero-coded, as the template's `High 29 NotTrusted Unencoded` says.
    TriggeredSound(ferroan_protocol::msgs::SoundTrigger),
    /// `SendXferPacket` (Q735): one chunk of an Xfer download the frame's
    /// `XferModule` produced, already framed as the message the circuit
    /// encodes. C# hand-builds the datagram with the flag byte clear — "Xfer
    /// control must provide reliabialty" (`LLClientView.cs` 2991–2996) — and
    /// writes it on the task category (3037), so the circuit carries it plain
    /// and not reliable, as it does `SimStats`.
    Xfer(ferroan_protocol::msgs::SendXferPacket),
    /// `InitiateDownload` (Q737, P5.18e): the terrain download's opening
    /// packet, built whole by the frame for the one viewer who asked — the
    /// requesting agent, the Xfer file's name and the viewer's own file name.
    /// C# writes it with `OutPacket` on the `Asset` category, reliable and
    /// not zero-coded (`LLClientView.cs` 6068-6075; the template marks 403
    /// `Unencoded`), so the circuit carries it plain and reliable as the
    /// default encoding gives, on the task outbox the way `CreateUpdate`
    /// rides it (Q213). The frame stamps `AgentData.AgentID`; there is no
    /// session field for the circuit to add.
    InitiateDownload(Box<ferroan_protocol::msgs::InitiateDownload>),
    /// `SendXferRequest` (Q738, P5.18g): the terrain upload's opening ask, for
    /// the one viewer whose `terrain`/`upload filename` the region began. C#
    /// builds it through `RequestXferPacket` and forces
    /// `Header.Zerocoded = true` (`LLClientView.cs` 6049-6056), then
    /// `OutPacket`s it on the `Asset` category; the template marks 156
    /// `Zerocoded`, so the force agrees with the default the circuit gives and
    /// the payload is zero-coded and reliable. The packet carries no
    /// `AgentData` — its one block is `XferID`, with the viewer's own file name
    /// in `Filename` — so there is no session field for the circuit to add.
    RequestXfer(ferroan_protocol::msgs::RequestXfer),
    /// `SendConfirmXfer` (Q738, P5.18g): the ack one uploaded `SendXferPacket`
    /// earned. C# forces `Header.Zerocoded = true` here too
    /// (`LLClientView.cs` 6061-6065) and the template marks 19 `Unencoded`, so
    /// unlike `RequestXfer` above this is the one of the three whose coding the
    /// pin overrides: zero-coded and reliable. `XferID.Packet` carries the
    /// number the viewer sent with its last-packet bit still on, as
    /// `XferReceive` (103, 129) passes it.
    XferConfirm(ferroan_protocol::msgs::ConfirmXferPacket),
    /// `SendAbortXferPacket` (Q738, P5.18g): the abort one refused upload ended
    /// it with (`EstateTerrainXferHandler.cs` 144). C# does not build a packet
    /// here — it hand-copies a 10-byte header whose first byte is
    /// `Helpers.MSG_RELIABLE` with no zero coding, writes the id and a
    /// zero result, and sends 22 bytes on the `Asset` category
    /// (`LLClientView.cs` 3040-3059). The generated `AbortXfer` is those same 22
    /// bytes, plain and reliable, so `encode_payload`'s defaults are the wire's.
    XferAbort(ferroan_protocol::msgs::AbortXfer),
    /// `SendLandAccessListData` (Q651): one `ParcelAccessListReply` of the
    /// access or the ban bucket, built by the frame for the requesting viewer.
    /// C# writes it reliable on the task category (`OutPacket`,
    /// `LLClientView.cs` 6917) and zero-codes it (`Header.Zerocoded`, 6916;
    /// the packet class defaults the reliable flag), as the template marks 216.
    AccessListReply(ParcelAccessListReply),
    /// `SendAttachedSoundGainChange` (`LLClientView.cs` 3341–3348): `OutPacket`
    /// on the task category, like the trigger above. The generated packet class
    /// sets `Header.Reliable` and leaves `Zerocoded` clear, and the template
    /// marks packet 14 `Medium 14 Trusted Unencoded`, so this is reliable and
    /// not zero-coded.
    AttachedSoundGainChange(ferroan_protocol::msgs::AttachedSoundGainChange),
    /// `SendPlayAttachedSound` (`LLClientView.cs` 3306–3318, Q613): `OutPacket`
    /// on the task category, and the method sets no header field, so the
    /// generated packet's defaults are the wire's. The template marks packet
    /// 13 `Medium 13 Trusted Unencoded`: reliable, two-byte number, not
    /// zero-coded, as the capture's flag byte 64 records.
    AttachedSound(ferroan_protocol::msgs::AttachedSound),
    /// `SendPreLoadSound` (`LLClientView.cs` 3291–3304, Q613): `OutPacket` on
    /// the task category, and the one header field of the four sound senders
    /// it touches — `Header.Zerocoded = true` (3302). The send path keeps the
    /// zero coding only when it is not longer (`LLUDPServer.cs` 774–792) and
    /// clears the flag otherwise, which is the capture's flag byte 64 on a
    /// UUID payload; the circuit asks for the zero coding and lets
    /// `build_raw` decide, as the `ForceObjectSelect` arm does.
    PreloadSound(ferroan_protocol::msgs::PreloadSound),
    /// `ClientSendDetailedEstateData` (Q715): one packet of the estate
    /// floater's reply to this client — the `estateupdateinfo` packet or one
    /// `setaccess` list, built by the scene's `estate_floater`. C# writes both
    /// through `LLClientView.OutPacket` on the `Task` category
    /// (`LLClientView.cs` 6563 and 6724), so this is reliable and zero-coded
    /// as the template marks 260. The `setaccess` packets carry the viewer's
    /// agent id and leave `SessionID` for this side to stamp (6518-6519); the
    /// `estateupdateinfo` packet carries neither id (6698-6701) and must not
    /// be stamped, so `take_avatar_packets` tells the two apart on the
    /// method name.
    EstateOwnerMessage(Box<ferroan_protocol::msgs::EstateOwnerMessage>),
    /// `SendParcelMediaUpdate` (Q661, `LLClientView.cs` 13081-13097): this
    /// viewer's `ParcelMediaUpdate` (420), built by the scene's
    /// `parcel_media` for every root viewer stamped on the parcel whose media
    /// changed. C# writes it through `LLClientView.OutPacket` on the `Task`
    /// category (13096) and the template marks 420 `Unencoded`
    /// (`message_template.msg` 8991), so this is reliable and not zero-coded;
    /// the pin's own packet class sets `Header.Reliable` and leaves
    /// `Zerocoded` clear, as the recording in `fixtures/parcel-media` shows.
    ParcelMediaUpdate(Box<ferroan_protocol::msgs::ParcelMediaUpdate>),
    /// `SendParcelMediaCommand` (Q661, `LLClientView.cs` 13071-13079): this
    /// viewer's `ParcelMediaCommandMessage` (419), the flags, the command and
    /// the time. The same `Task` category (13078) and the same `Unencoded`
    /// marking (8978), so reliable and not zero-coded like the update above.
    ParcelMediaCommandMessage(Box<ferroan_protocol::msgs::ParcelMediaCommandMessage>),
    /// `SendTakeControls` (Q475, `LLClientView.cs` 2948-2964): the
    /// `ScriptControlChange` (189) a script's `llTakeControls` writes to the
    /// controlling viewer — the controls word, the take and pass-on flags in
    /// one DataBlock. C# writes it through `LLClientView.OutPacket` on the
    /// `Task` category (2962) and the template marks 189 `Unencoded`
    /// (`message_template.msg` 4266), so reliable and not zero-coded; the
    /// packet carries no `AgentData`, so there is no session to stamp.
    ScriptControlChange(Box<ferroan_protocol::msgs::ScriptControlChange>),
    /// `SendScriptQuestion` (Q809, `LLClientView.cs` 12481-12499): the
    /// `ScriptQuestion` (188) a running script's `llRequestPermissions` puts
    /// to the granter's viewer — the task and item ids, the root part's name
    /// and owner, the requested mask and the script's experience id
    /// (`LSLSystemAPI.cs` 3401-3403 at Pin10). C# writes it through
    /// `LLClientView.OutPacket` on the `Task` category (12498) and the
    /// template marks 188 `Unencoded` (`message_template.msg` 4245), so
    /// reliable and not zero-coded; like `ScriptControlChange` the packet
    /// carries no `AgentData`, so there is no session to stamp. Its
    /// `Experience` block is a separate template group the encoder writes
    /// always, which `fixtures/oracle/packet/ScriptQuestion.bin` measures.
    ScriptQuestion(Box<ferroan_protocol::msgs::ScriptQuestion>),
    /// `SendScriptRunningReply` (Q846, `LLClientView.cs` 3694–3717): the
    /// `ScriptRunningReply` (244) a viewer's (243) `GetScriptRunning` — the
    /// Running checkbox's read — answers, with the object and item ids the
    /// viewer asked about and whether the script runs. C# writes it through
    /// `LLClientView.OutPacket` on the `Task` category (3706), the template
    /// marks 244 `Unencoded` (`message_template.msg` 5464) and the pin's own
    /// capture of it carries flag byte 64 — `PacketFlags::RELIABLE` with
    /// `ZEROCODED` (128) off — so the circuit writes it reliable and plain, as
    /// it does `ScriptQuestion` above. The packet carries no `AgentData`, so
    /// there is no session to stamp. The pin's other answer form,
    /// `IEventQueue.ScriptRunningEvent` (`EventQueueGetHandlers.cs` 409–435),
    /// is the one a default region reaches, and Q846 delivers it: the region
    /// installs a sink over `CapsRegistry::enqueue_raw_for`, the frame queues
    /// the element through it and this feed carries nothing
    /// (`crates/ferroan-scene/src/frame/scene_script_control.rs` 222–236).
    /// The element's `Engine` and `EngineChoice` pair
    /// (`EventQueueGetHandlers.cs` 427–431) is delivered for both widths: it
    /// rides `WantsScriptEngines` (`LLClientView.cs` 3719–3724), which asks the
    /// region's caps module per reply whether this viewer listed `SetScriptEngine`
    /// in its seed request — `BunchOfCaps.cs` 322–323 latches
    /// `Caps.CapsFlags.ScriptEngineChoice`, the 0x4000 bit `Caps.cs` 129–130
    /// names — so the region installs the question as a probe beside the sink
    /// above and a viewer with no registration is told no script's engines, as
    /// the pin's null caps module tells none. The bit has no place in the caps
    /// **word**, which is what `crates/ferroan-scene/src/light_share.rs` records,
    /// and its reader is that probe and not the word. The element's bytes are a
    /// recording and not literals of the test's own:
    /// `tools/script-control-oracle` runs the pin's own `StartEvent`,
    /// `EndEventToBytes` and `ScriptRunningEvent` over libomv's `LLSDxmlEncode2`
    /// at 1.2.9 and writes `fixtures/script-control/cases.txt`, whose sha256 and
    /// pin line the scene's test holds, over ten element cases — the pin's three
    /// compile targets, the stopped state, one and two zero ids and the four
    /// engine states (`docs/testing/oracles/script-control-oracle.md`).
    ScriptRunningReply(Box<ferroan_protocol::msgs::ScriptRunningReply>),
    /// `SendRemoveInventoryItem` (270, Q571d): the worn item a ground detach
    /// dropped leaves the viewer's inventory
    /// (`AttachmentsModule.cs` 892 at Pin10). The pin's sender sets
    /// `Header.Zerocoded` on a packet class whose constructor leaves it off
    /// and writes it on the `Asset` category, which this circuit does not
    /// model, so the task outbox carries it as it carries `CreateUpdate`
    /// above (Q213, Q683). The frame builds the message and leaves
    /// `AgentData.SessionID` nil; this side stamps the circuit's own session,
    /// which is what `SessionId` is.
    RemoveInventoryItem(Box<ferroan_protocol::msgs::RemoveInventoryItem>),
    /// `SendClearFollowCamProperties` (160): the scripted camera an object set
    /// is cleared, and two rows send it. Q571d's ground detach clears it,
    /// `AttachmentsModule.ClearScriptedCamera` (911–914) through
    /// `sp.ControllingClient?.` — an absent client sends nothing; Q480c's
    /// `llClearCameraParams` sends the same packet to the granting viewer on a
    /// granted call (`LSLSystemAPI.cs` 3678 at Pin10). The pin writes it on the
    /// `Task` category and the template marks 160 `Trusted Unencoded`, and the
    /// packet class sets no header field, so the circuit's reliable and plain
    /// defaults are the wire's. The packet carries no `AgentData`, so there is
    /// no session to stamp.
    ClearFollowCamProperties(Box<ferroan_protocol::msgs::ClearFollowCamProperties>),
    /// `SendGenericMessage` (Q569d, `LLClientView.cs` 1335-1408): one
    /// viewer's `GenericMessage` (261) — the light-share push's `Windlight`
    /// and `WindlightReset` ride it (`EnvironmentModule.SendLightShare`
    /// 908-914). The pin hand-builds the packet from the static
    /// `GenericMessageHeader` (1258-1263, reliable only — "not doing spec
    /// zeroencode on this"), so the circuit stamps the viewer's own agent and
    /// session into `AgentData` (1344-1345) and forces plain coding; the
    /// transaction id is the pin's `UUID.Zero` (1346). The category is
    /// `Task`, which the task outbox models, and the parameter cut at 255
    /// (1377-1378) is the `var1` writer's own.
    GenericMessage(Box<ferroan_protocol::msgs::GenericMessage>),
    /// `SendLandObjectOwners` (Q655): the admitted viewer's parcel object
    /// owners. The frame builds the packet
    /// (`ferroan_scene::parcels::object_owner_reply`); `OutPacket` on the task
    /// category writes it reliable and zero-coded
    /// (`LLClientView.cs` 6975–7007, template 57).
    ParcelObjectOwners(ferroan_protocol::msgs::ParcelObjectOwnersReply),
    /// `SendSetFollowCamProperties` (Q480c, `LLClientView.cs` 13103-13121):
    /// the granting viewer's `SetFollowCamProperties` (159), the object's
    /// root UUID and the camera parameter pairs its granted
    /// `llSetCameraParams` built (`LSLSystemAPI.cs` 3666). The `Task`
    /// category (13120) and `Unencoded` (`message_template.msg` 3632) make
    /// it reliable and not zero-coded; the packet carries no `AgentData`, so
    /// there is no session to stamp. Its clearer, 160, is
    /// [`AvatarPacket::ClearFollowCamProperties`] further up, which Q480c's
    /// `llClearCameraParams` and Q571d's ground detach both send.
    SetFollowCamProperties(Box<ferroan_protocol::msgs::SetFollowCamProperties>),
    /// `SendViewerTime` (Q569e, `LLClientView.cs` 3350-3365): one viewer's sun
    /// phase, reached from `EnvironmentModule.UpdateClientsSunTime`'s two
    /// `client.SendViewerTime` calls (966 advanced, 982 legacy). C# sets
    /// `Header.Reliable = false` (3362) and `Header.Zerocoded = true` (3363)
    /// by hand over a packet class the template marks `Trusted Unencoded`
    /// (`message_template.msg` 3404), so the wire's packet is **unreliable and
    /// zero-coded** and the circuit's arm forces both, the opposite way round
    /// from the `InstantMessage` arm above. The three legacy constants and the
    /// two zero vectors are the packet's own (3356-3360); the category is
    /// `Task` (3364); and the packet carries no `AgentData`, so there is no
    /// session to stamp.
    ViewerTime(Box<ferroan_protocol::msgs::SimulatorViewerTimeMessage>),
    /// `SendAdminResponse` (Q858): the (258) `GrantGodlikePowers` that answers
    /// this viewer's own `RequestGodlikePowers` (257), carrying the level the
    /// region's `GodController` settled on. The circuit builds the packet and
    /// narrows the level to its one `GodLevel` byte, as
    /// `LLClientView.SendAdminResponse` (3514-3524) does at 3520, stamps its
    /// own agent and session (3517-3518) and a nil token (`GodController.cs`
    /// 219). `Task` (3523) and `Trusted Unencoded` (`message_template.msg`
    /// 5727) make it reliable and not zero-coded.
    GrantGodlikePowers(i32),
    /// `SendLoadURL` (Q368, `LLClientView.cs` 3246-3257): one viewer's
    /// `LoadURL` (194), built whole by the frame's dialog seat from that
    /// viewer's `llLoadURL`. The pin writes on the `Task` category (3256), the
    /// template marks 194 `Trusted Unencoded`
    /// (`message_template.msg` 4353) and the packet class sets no header
    /// field, so the circuit's reliable and plain defaults are the wire's and
    /// its arm needs no override. The packet carries no `AgentData`, so there
    /// is no session to stamp.
    LoadURL(Box<ferroan_protocol::msgs::LoadURL>),
    /// `SendDialog` (Q368, 3259-3289) and `SendTextBoxRequest` (13455-13484):
    /// the one `ScriptDialog` packet (190) both `llDialog` and `llTextBox`
    /// reach, built whole by the frame's dialog seat. Both write on the `Task`
    /// category, the template marks 190 `Trusted Zerocoded`
    /// (`message_template.msg` 4279) and the packet class carries it, so
    /// `encode_payload` answers the wire's zero coding and reliability. The
    /// packet carries no `AgentData`, so there is no session to stamp.
    ScriptDialog(Box<ferroan_protocol::msgs::ScriptDialog>),
    /// `SendScriptTeleportRequest` (Q368, 3871-3882): one viewer's
    /// `ScriptTeleportRequest` (195), built whole by the frame's dialog seat
    /// from that viewer's `llMapDestination`. The sender sets
    /// `Header.Zerocoded = true` by hand (3874) over a template that marks 195
    /// `Trusted Unencoded` (`message_template.msg` 4371), so the wire's packet
    /// is zero-coded where the circuit's default is plain and the arm forces
    /// it, as the [`AvatarPacket::ViewerTime`] arm does for 150. The category
    /// is `Task` (3881). The packet carries no `AgentData`, so there is no
    /// session to stamp.
    ScriptTeleportRequest(Box<ferroan_protocol::msgs::ScriptTeleportRequest>),
    /// `SendViewerEffect` (Q865, `LLClientView.cs` 3367-3378): one viewer's
    /// `ViewerEffect` (17), the blocks `Scene.ProcessViewerEffect`
    /// (`Scene.PacketHandlers.cs` 493-529) decided this viewer is to see. The
    /// frame builds the packet once and shares it behind an `Arc`, so this side
    /// holds the same packet and the circuit encodes it as it stands. The pin
    /// leaves both `AgentData` assignments commented out (3371-3372) and writes
    /// on the `Task` category (3377), so no session is stamped and the task
    /// outbox carries it; the template marks 17 `NotTrusted Zerocoded`
    /// (`message_template.msg` 8488), which the generated packet carries.
    ViewerEffect(Arc<ferroan_protocol::msgs::ViewerEffect>),
    /// `SendTaskInventory` (Q856, `LLClientView.cs` 2971-2988): one prim's task
    /// inventory, the answer to the viewer's `RequestTaskInventory` (289). C#
    /// hand-builds it — a ten-byte header carrying `Helpers.MSG_RELIABLE` and
    /// nothing else, the task id at 10, the serial at 26, the name's length at 28
    /// and the name at 29 — over the comment "not doing spec zeroencode on this"
    /// (2964-2969), and writes it on the `Task` category. The generated packet is
    /// those same bytes, so the wire carries it reliable and **not** zero-coded
    /// even though the template marks 290 `Zerocoded`, and the circuit's arm
    /// overrides the coding alone. The packet carries no `AgentData`, so there is
    /// no session to stamp. The file it names rides the feed as
    /// [`AvatarPacket::Xfer`] once the viewer asks for it.
    ReplyTaskInventory(Box<ferroan_protocol::msgs::ReplyTaskInventory>),
    /// `SendAsset` (Q939, `LLClientView.cs` 3740-3758) and `SendAssetNotFound`
    /// (3810-3821): the answer a `TransferRequest` (153) earns when a viewer
    /// opens a notecard or a script — the packet that says how big the asset is
    /// and how many chunks are coming, or, at `Status` -2, that there is none.
    /// The template marks 154 `Zerocoded` and the pin sets `Header.Zerocoded`
    /// true at 3757 and 3819, so the wire is zero-coded by the circuit's own
    /// default and the arm forces nothing. The pin writes it on the `Asset`
    /// category (3758, 3820) and the circuit writes it there too: this variant
    /// and [`AvatarPacket::TransferPacket`] are the two the circuit routes to
    /// its own asset bucket rather than the task outbox, each with its own token
    /// bucket beside the task one, so a viewer advertising `Task` and `Asset` at
    /// different rates is served its answer at the asset rate (Q939). The
    /// category is the one figure of the three this family sends that the wire
    /// does not carry. The packet carries no `AgentData`, so there is no session
    /// to stamp.
    TransferInfo(Box<ferroan_protocol::msgs::TransferInfo>),
    /// **One chunk of an asset**, and one feed entry per chunk, because that is
    /// the pin's own shape: `SendAsset`'s loop at 3779-3806 stamps each packet
    /// with the request's `TransferID` (3784), the literal `ChannelType` 2
    /// (3783), the chunk's number (3782), `Status` 0 on every chunk but the last
    /// and 1 on it (3795, 3799) and the chunk's own bytes (3790), then calls
    /// `OutPacket` on the `Asset` category (3802) — one packet per chunk, as
    /// [`AvatarPacket::Xfer`] does for a terrain run.
    ///
    /// The template marks 17 `Unencoded` while the pin sets `Header.Zerocoded`
    /// true at 3768 and 3801, so the arm **overrides the coding** to zero — the
    /// shape [`AvatarPacket::ScriptTeleportRequest`] and
    /// [`AvatarPacket::ReplyTaskInventory`] already use, and the one packet of
    /// the four the transfer family sends whose default differs.
    ///
    /// One entry per chunk is also what lets the reliable window be the bound. A
    /// split message is admitted against the whole of that window at once and the
    /// window is 256 (`ferroan_protocol::reliability::MAX_UNACKED`), so a single
    /// entry carrying a run of 257 chunks or more would be held for the life of
    /// the connection and take every packet behind it with it; the circuit's hold
    /// is all-or-nothing per message. `ferroan-scene`'s `transfer.bytes` is the
    /// figure that keeps a run inside the feed's own bound of 4096 entries per
    /// viewer (`ferroan_scene::MAX_AVATAR_PACKETS`): 1 MiB is 1748 chunks.
    ///
    /// The packet carries no `AgentData`, so there is no session to stamp.
    TransferPacket(Box<ferroan_protocol::msgs::TransferPacket>),
    /// `LLClientView.SendTerminateFriend` (Q972, 4167-4174): the (300) that
    /// ends a friendship, and the one of the four below that carries a session.
    /// `SendTerminateFriend` stamps the **sending** viewer's own `m_agentId` and
    /// `SessionId` (4170-4171) and names the other party at `ExBlock.OtherID`
    /// (4172); this variant is the copy that reached a viewer **other than the
    /// caller**, so the region wrote `AgentData.AgentID` as that viewer's own id
    /// and left `SessionID` nil for the circuit to stamp from
    /// `CircuitExpect.session_id`, the [`AvatarPacket::RegionInfo`] arm's shape.
    /// The template marks 300 `NotTrusted Unencoded` and the packet class sets
    /// no header field, so `encode_payload`'s reliable and plain defaults are the
    /// wire's and the arm needs no override.
    TerminateFriendship(ferroan_protocol::msgs::TerminateFriendship),
    /// `LLClientView.SendChangeUserRights` (Q972, 13438-13452): the (321) a
    /// rights change is announced with, and the one of the four with **no
    /// session** to stamp — `ChangeUserRights.AgentData` carries only the
    /// `AgentID`, which 13442 sets to the **requester** on both circuits, so the
    /// requester's copy and the friend's are byte-identical and both arrive here
    /// already built. The template marks 321 `Trusted Unencoded`.
    ChangeUserRights(ferroan_protocol::msgs::ChangeUserRights),
    /// `LLClientView.SendAgentOnline` (Q972, 3446-3462): the (322)
    /// `FriendsModule.LocalGrantRights` (1028-1054) raises for the friend when
    /// the CanSeeOnline bit moved and the new rights set it (1037-1038). This is
    /// the copy that rides the feed and not the answer: the circuit's own
    /// `SendAgentOnline` — reached through `SceneReply::PresenceNotifications` —
    /// builds one from a list of ids, and this one arrives built. The packet
    /// carries no `AgentData`, so there is no session to stamp, and the template
    /// marks 322 `Trusted Unencoded`.
    OnlineNotification(ferroan_protocol::msgs::OnlineNotification),
    /// `LLClientView.SendAgentOffline` (3464-3478), the (323) beside
    /// [`AvatarPacket::OnlineNotification`] and for the same reason: 1039-1040
    /// takes it when the bit moved and the new rights cleared it. The template
    /// marks 323 `Trusted Unencoded`.
    OfflineNotification(ferroan_protocol::msgs::OfflineNotification),
    /// `SendAssetUploadCompleteMessage` (Q931): the (334) a wearable's upload
    /// ends with. C# takes the type, the success flag and the stored asset's
    /// full id and writes the three into the one `AssetBlock`
    /// (`LLClientView.cs` 6037-6045, the assignments at 6040-6042), forces
    /// `Header.Zerocoded = true` (6043) and `OutPacket`s on the `Asset` category
    /// (6044). The template marks 334 `Unencoded`
    /// (`message_template.msg` 7394-7401), so — as with `XferConfirm` above and
    /// unlike `RequestXfer` — this is the one of the upload family whose coding
    /// the pin overrides and the circuit has to override with it: zero-coded, and
    /// reliable from `OutPacket`'s default.
    ///
    /// Whether the zero-code bit survives the datagram is `SendPacketData`'s
    /// decision and not this variant's: the coding is kept only while it is not
    /// longer (`LLUDPServer.cs` 767-784), and the captured
    /// `fixtures/oracle/packet/AssetUploadComplete.bin` — flag 64 on a 22-byte
    /// payload — is one where it is not, so that packet leaves plain. The pin
    /// writes it on the `Asset` category (6044) and so does Ferroan: both
    /// routers carry it on the asset outbox, `avatar_bucket`'s arm in
    /// `circuit.rs` and `PacketCategory::of`'s in `avatars.rs`, which is why it
    /// joins neither the eight `Asset`-category packets `AvatarBucket` records
    /// as deviations nor a row of its own, and why the count in that note does
    /// not move. The packet carries no `AgentData`, so there is no session to
    /// stamp.
    AssetUploadComplete(ferroan_protocol::msgs::AssetUploadComplete),
}

/// `LLClientView.SendAttachedSoundGainChange` (`LLClientView.cs`
/// 3341–3348): the part's UUID and the clamped gain into `DataBlock`, in the
/// order the template carries them. The method touches no header field, so the
/// generated packet's own defaults are the wire's.
pub fn attached_sound_gain_change(
    change: &ferroan_scene::avatars::AttachedSoundGainChange,
) -> ferroan_protocol::msgs::AttachedSoundGainChange {
    let mut packet = ferroan_protocol::msgs::AttachedSoundGainChange::default();
    packet.data_block.object_id = change.object_id;
    packet.data_block.gain = change.gain;
    packet
}

/// `LLClientView.SendPlayAttachedSound` (`LLClientView.cs` 3306–3318, Q613):
/// the five fields into `DataBlock`, in the packet's own order — the method's
/// parameters arrive as `(soundID, objectID, ownerID, gain, flags)`, and
/// `SoundModule.PlayAttachedSound` 147–148 and 158–159 pass the part's owner
/// and uuid in that order. The method touches no header field, so the
/// generated packet's own defaults are the wire's.
pub fn attached_sound(
    sound: &ferroan_scene::avatars::AttachedSound,
) -> ferroan_protocol::msgs::AttachedSound {
    let mut packet = ferroan_protocol::msgs::AttachedSound::default();
    packet.data_block.sound_id = sound.sound_id;
    packet.data_block.object_id = sound.object_id;
    packet.data_block.owner_id = sound.owner_id;
    packet.data_block.gain = sound.gain;
    packet.data_block.flags = sound.flags;
    packet
}

/// `LLClientView.SendPreLoadSound` (`LLClientView.cs` 3291–3304, Q613): the
/// three fields into the one `DataBlock`, in the packet's own order —
/// `ObjectID`, `OwnerID`, `SoundID` — as the sender's one-element block array
/// (3296–3301) holds them. The sender's `Header.Zerocoded = true` (3302) is
/// not a packet field this builder carries: the circuit's arm asks for the
/// zero coding and `build_raw` keeps it only when it is not longer, as
/// `SendPacketData` does (`LLUDPServer.cs` 774–792).
pub fn preload_sound(
    sound: &ferroan_scene::avatars::PreloadSound,
) -> ferroan_protocol::msgs::PreloadSound {
    ferroan_protocol::msgs::PreloadSound {
        data_block: vec![ferroan_protocol::msgs::preload_sound::DataBlock {
            object_id: sound.object_id,
            owner_id: sound.owner_id,
            sound_id: sound.sound_id,
        }],
        ..Default::default()
    }
}

/// `LLClientView.SendTriggeredSound` (`LLClientView.cs` 3327–3339): the seven
/// fields into `SoundData`, in the order the template carries them. `SendTriggeredSound`
/// is `OutPacket` on the task category, and the generated packet class sets
/// `Header.Reliable` while leaving `Zerocoded` clear.
pub fn triggered_sound(sound: &ferroan_scene::avatars::TriggeredSound) -> SoundTrigger {
    let mut packet = SoundTrigger::default();
    packet.sound_data.sound_id = sound.sound_id;
    packet.sound_data.owner_id = sound.owner_id;
    packet.sound_data.object_id = sound.object_id;
    packet.sound_data.parent_id = sound.parent_id;
    packet.sound_data.handle = sound.handle;
    packet.sound_data.position = Vec3::from(sound.position);
    packet.sound_data.gain = sound.gain;
    packet
}

/// `SendAlertMessage` (`LLClientView.cs` 3186–3192). The body is
/// `Util.StringToBytes256(message)` — `Utils.StringToBytes` with a 255 length
/// (`Util.cs` 2880–2883), the same rule and the same probed boundary inputs
/// [`agent_alert`] carries: the text stops at its first NUL, the content is
/// cut at 254 bytes on a character boundary, the terminator NUL is appended
/// only when content was produced, and empty content is an empty field. An
/// empty `AlertInfo` is a count of zero, and nothing follows it.
///
/// Q691 (P5.75b) routes caller-controlled text here — a remote-admin
/// broadcast's message is as long as the request body allows — so the field
/// is the pinned 255-byte one and not the whole text with a terminator
/// appended: before this row the builder was `str_field`, which the short
/// constants every earlier caller sends cannot tell from the pinned rule, and
/// a long or NUL-carrying message would have written a field the pin never
/// writes. docs/found/Q691.md records the change.
pub fn alert_message(text: &str) -> AlertMessage {
    let mut message = AlertMessage::default();
    message.alert_data.message = crate::arrival::string_to_bytes(text, 255);
    message
}

/// `RestartModule.DoOneNotice`'s countdown notice (`RestartModule.cs`
/// 203–217), written through `LLClientView.SendAlertMessage(message, info,
/// extra)` (`LLClientView.cs` 3210–3223): the same `AlertMessage`
/// [`alert_message`] builds, except its one `AlertInfo` block is filled.
/// `AlertData.Message` and the block's `Message` are both
/// `"RegionRestartSeconds"`, and the block's `ExtraParams` carry
/// `Util.StringToBytes256` of the LLSD XML `OSDParser.SerializeLLSDXmlString`
/// writes for `{NAME: <region name>, SECONDS: <seconds to the next rung>}` —
/// [`to_xml_spaced`], in the map's insertion order, NAME before SECONDS as the
/// pin's two `osd.Add` calls place them. Every field takes the same 255-byte
/// bound `StringToBytes256` cuts at, so a long region name truncates the XML
/// exactly where the pin's does.
pub fn restart_notice(sim_name: &str, seconds: i32) -> AlertMessage {
    const ID: &str = "RegionRestartSeconds";
    let mut osd = Llsd::new_map();
    osd.insert("NAME", Llsd::String(sim_name.to_owned()));
    osd.insert("SECONDS", Llsd::Integer(seconds));
    let xml_bytes = to_xml_spaced(&osd);
    let xml = String::from_utf8_lossy(&xml_bytes);
    let mut message = AlertMessage::default();
    message.alert_data.message = crate::arrival::string_to_bytes(ID, 255);
    message.alert_info = vec![ferroan_protocol::msgs::alert_message::AlertInfo {
        message: crate::arrival::string_to_bytes(ID, 255),
        extra_params: crate::arrival::string_to_bytes(&xml, 255),
    }];
    message
}

/// `SendAgentAlertMessage` (`LLClientView.cs` 3232–3243): the "/" that puts
/// the message in the viewer's top-right box, unless it is modal or already
/// carries one of the special formats the aware modules send. The agent id is
/// the receiving viewer's own. `StringToBytes256` hands the text to
/// `Utils.StringToBytes` with a 255 length (`Util.cs` 2851–2868), and the
/// pin's own assembly (UtopiaSkye.OpenMetaverse.Types 1.2.9, the version the
/// pin's `Directory.Build.props` references) was probed with the boundary
/// inputs: the text stops at its first NUL, the content is cut at 254 bytes
/// on a character boundary, the terminator NUL is appended only when content
/// was produced, and empty content is an empty field — so the whole field is
/// at most 255 bytes, and a message of 255 or more characters loses its tail.
pub fn agent_alert(agent: uuid::Uuid, message: &str, modal: bool) -> AgentAlertMessage {
    let special = message.starts_with("ALERT: ")
        || message.starts_with("NOTIFY: ")
        || message == "Home position set."
        || message == "You died and have been teleported to your home location";
    let text = if !modal && !special {
        format!("/{message}")
    } else {
        message.to_owned()
    };
    let mut alert = AgentAlertMessage::default();
    alert.agent_data.agent_id = agent;
    alert.alert_data.modal = modal;
    // The stop the probe read off the pin: the first NUL, else the content
    // bound; `floor_char_boundary` then never cuts a character, and empty
    // content is the empty field the pin emits, not a lone terminator.
    let end = text.floor_char_boundary(text.find('\0').unwrap_or(text.len()).min(254));
    alert.alert_data.message = if end == 0 {
        Vec::new()
    } else {
        str_field(&text[..end])
    };
    alert
}

/// `SendAgentAlertMessage(text, false)` (Q73) — the same rule under the
/// name the rez path landed with (`LLClientView.cs` 3232–3244). It
/// delegates to [`agent_alert`] with `modal` false, so the slash rule, the
/// receiving viewer's agent id and the 255-byte field are written once and
/// the two rows cannot drift apart.
pub fn agent_alert_message(agent: uuid::Uuid, text: &str) -> AgentAlertMessage {
    agent_alert(agent, text, false)
}

/// `SendBlueBoxMessage` (Q711): the money module's buy refusal as an
/// `ImprovedInstantMessage`, addressed to the refusing client's viewer.
/// `SendInstantMessage` (`LLClientView.cs` 1167–1256) hand-builds the packet
/// from the `GridInstantMessage` the module constructs (`SampleMoneyModule.cs`
/// 805, 811 through `SendBlueBoxMessage` 3409): the from and session ids zero,
/// the recipient, dialog 1, the im session the zero from xors to the
/// recipient, the wall timestamp the constructor stamps
/// (`GridInstantMessage.cs` 105–112), and the message NUL-terminated —
/// `osUTF8Getbytes` appends the terminator and counts it (`Util.cs`
/// 3063–3067), the shape [`string_to_bytes`] keeps at the same 1024 limit.
/// The empty name and bucket, the zero region, position and estate the
/// constructors leave are the defaults.
pub fn blue_box_message(to: uuid::Uuid, text: &str) -> ImprovedInstantMessage {
    let mut message = ImprovedInstantMessage::default();
    message.message_block.to_agent_id = to;
    message.message_block.dialog = 1;
    message.message_block.id = to;
    message.message_block.timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as u32;
    message.message_block.message = crate::arrival::string_to_bytes(text, 1024);
    message
}

impl AvatarPacket {
    pub fn camera_constraint(plane: [f32; 4]) -> Self {
        let mut packet = CameraConstraint::default();
        packet.camera_collide_plane.plane = plane.into();
        Self::CameraConstraint(packet)
    }
}

/// `SendAnimations` (`LLClientView.cs` 4666–4732) of `source`'s set to
/// `viewer`. Its own viewer gets the animations that name an object first,
/// then the rest, and the objects of the first group: an animation whose
/// object is the agent or nil names none. Every other viewer gets the
/// animations in set order and no objects. `PhysicalAvatarEventList` is
/// empty. The set holds at most 255 animations (`region.agent-animations`),
/// so the one-byte count C# writes always matches the blocks.
pub fn avatar_animation(
    viewer: uuid::Uuid,
    source: uuid::Uuid,
    set: &[crate::Anim],
) -> AvatarAnimation {
    let block = |anim: &crate::Anim| avatar_animation::AnimationList {
        anim_id: anim.animation,
        anim_sequence_id: anim.sequence,
    };
    let mut message = AvatarAnimation {
        sender: avatar_animation::Sender { id: source },
        omitted_trailing_blocks: 0,
        ..Default::default()
    };
    if source == viewer {
        let names_object =
            |anim: &&crate::Anim| !(anim.object_id == source || anim.object_id.is_nil());
        let (with, without): (Vec<&crate::Anim>, Vec<&crate::Anim>) =
            set.iter().partition(names_object);
        message.animation_list = with
            .iter()
            .chain(&without)
            .map(|anim| block(anim))
            .collect();
        message.animation_source_list = with
            .iter()
            .map(|anim| avatar_animation::AnimationSourceList {
                object_id: anim.object_id,
            })
            .collect();
    } else {
        message.animation_list = set.iter().map(block).collect();
    }
    message
}

/// `SendKillObject`: the ids in order, 200 to a packet.
pub fn kill_packets(ids: &[u32]) -> Vec<KillObject> {
    ids.chunks(KILLS_PER_PACKET)
        .map(|chunk| KillObject {
            object_data: chunk
                .iter()
                .map(|id| kill_object::ObjectData { id: *id })
                .collect(),
            omitted_trailing_blocks: 0,
        })
        .collect()
}

/// `SendCoarseLocationUpdate`'s body: one location per listed avatar (X, Y,
/// Z/4), the viewer's own index and `Prey`, then the agents. Both counts are
/// written, empty or not.
pub fn coarse_update(
    locations: &[[u8; 3]],
    you: i16,
    prey: i16,
    agents: &[uuid::Uuid],
) -> CoarseLocationUpdate {
    use ferroan_protocol::msgs::coarse_location_update::{AgentData, Index, Location};
    CoarseLocationUpdate {
        location: locations
            .iter()
            .map(|[x, y, z]| Location {
                x: *x,
                y: *y,
                z: *z,
            })
            .collect(),
        index: Index { you, prey },
        agent_data: agents
            .iter()
            .map(|agent| AgentData { agent_id: *agent })
            .collect(),
        omitted_trailing_blocks: 0,
    }
}

/// Object-property payloads from one `ProcessEntityPropertyRequests` pass.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PropertySend {
    /// Zero-coded `ObjectProperties` payloads, message id included.
    pub objects: Vec<Vec<u8>>,
    /// Raw `ObjectPropertiesFamily` payloads. The circuit zero-codes them.
    pub families: Vec<Vec<u8>>,
}

/// The region's side of one viewer's entity updates.
pub trait EntityUpdates: Send + Sync {
    /// `HandleHasUpdates` for the task category.
    fn has_updates(&self) -> bool;
    /// `ProcessEntityUpdates(max_bytes)` for stored full and avatar terse updates.
    fn take_updates(&self, batch: &mut crate::TaskBatch);
    /// At most `max` waiting avatar packets, the oldest first, the task
    /// category's ahead of the land category's and the land category's ahead of
    /// the asset's. The rest wait for a later pass.
    ///
    /// The three categories were never one order: the pin writes each packet
    /// straight onto the outbox of its own category and services the outboxes
    /// independently, so this hands over the feed in
    /// [`ferroan_scene::PacketCategory::ALL`]'s order and not in the order the
    /// region sent them. A feed that keeps one queue for all three keeps one
    /// order, which is this method's and not the guarantee.
    fn take_avatar_packets(&self, max: usize) -> Vec<AvatarPacket>;

    /// At most `max` waiting avatar packets of **one** category, the oldest
    /// first, in the order the region sent them. The other two categories stay
    /// in their own queues and are not spent by this call.
    ///
    /// The circuit asks one category at a time and in
    /// [`ferroan_scene::PacketCategory::ALL`]'s order, and this is the door
    /// that lets it: with a single feed the circuit could only take the head,
    /// so a transfer answer's chunks filling the asset bucket reached past the
    /// health update waiting behind them and the update never left although the
    /// task outbox had credit and nothing was unacknowledged (Q939). The pin
    /// has no such coupling — `LLUDPClient.DequeueOutgoing` 528-540 inspects the
    /// categories in ascending number and sends from the first with a packet and
    /// room — and one queue per category is what makes the two the same shape.
    ///
    /// This has no default. A feed that keeps one queue for all three cannot
    /// answer for one category without spending the others, and an answer of
    /// "nothing" from a feed that holds something is the stall this removes
    /// wearing a different coat, so every implementation says for itself.
    fn take_avatar_packets_on(
        &self,
        category: ferroan_scene::PacketCategory,
        max: usize,
    ) -> Vec<AvatarPacket>;
    /// `SendInitialData` asked for another terrain and overlay pass.
    /// A feed that never reaches that gate leaves this false.
    fn take_land_pass(&self) -> bool {
        false
    }
    /// The wind `LayerData` the frame produced for this viewer since the last
    /// take. `SendWindData` writes the cached packet on every wind update; the
    /// packet is reliable and zero-coded. A feed that never reaches the wind
    /// gate leaves this `None`.
    fn take_wind(&self) -> Option<ferroan_scene::wind::WindPacket> {
        None
    }
    /// At most `max` of the terrain `LayerData` patches the frame's terrain
    /// check produced for this viewer since the last take, oldest first. The
    /// pin's legacy `SendToClients` (`TerrainModule.cs` 1126-1165) sends one
    /// patch per tainted patch to every client at once; a feed that never
    /// reaches the terrain gate leaves this empty. The circuit asks for the
    /// room the land bucket's reliable window leaves and the rest wait in the
    /// feed, bounded by `region.terrain-patches`, as
    /// [`Self::take_avatar_packets`] does for the avatar queue.
    fn take_terrain_patches(&self, _max: usize) -> Vec<ferroan_scene::TerrainLayer> {
        Vec::new()
    }
    /// `ProcessEntityPropertyRequests` with a fresh task budget.
    fn take_properties(&self, _budget: i32) -> PropertySend {
        PropertySend::default()
    }

    /// `Scene.TimeDilation`. A feed that is not a Jolt scene stays at 1,
    /// which is also the window's initial value.
    fn time_dilation(&self) -> f32 {
        1.0
    }
}

/// The feed and the wake an offer notifies.
#[derive(Clone)]
pub struct EntityFeed {
    pub updates: Arc<dyn EntityUpdates>,
    pub wake: Arc<Notify>,
}

impl std::fmt::Debug for EntityFeed {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("EntityFeed")
    }
}

/// The terse packets for `blocks`, in order. A block that would end at or
/// past `MAXPAYLOAD` starts the next packet. C# keeps the last such block in
/// the packet without counting it, so the viewer never reads it (TB85); here
/// it starts a packet like the others (D69).
pub(crate) fn terse_packets<T: AsRef<[u8]>, U: AsRef<[u8]>>(
    region_handle: u64,
    blocks: &[(T, U)],
    time_dilation: f32,
) -> Vec<ImprovedTerseObjectUpdate> {
    let mut packets = Vec::new();
    let mut current: Vec<ObjectData> = Vec::new();
    let mut end = FIRST_BLOCK_AT;
    for (block, texture) in blocks {
        let bytes = block.as_ref();
        let texture = texture.as_ref();
        let block_bytes = if bytes.len() == AVATAR_TERSE_LEN {
            AVATAR_BLOCK_BYTES
        } else {
            1 + bytes.len() + 2 + texture.len()
        };
        end += block_bytes;
        if end >= MAX_PAYLOAD && !current.is_empty() {
            packets.push(packet(
                region_handle,
                std::mem::take(&mut current),
                time_dilation,
            ));
            end = FIRST_BLOCK_AT + block_bytes;
        }
        current.push(ObjectData {
            data: bytes.to_vec(),
            texture_entry: texture.to_vec(),
        });
    }
    if !current.is_empty() {
        packets.push(packet(region_handle, current, time_dilation));
    }
    packets
}

fn packet(
    region_handle: u64,
    object_data: Vec<ObjectData>,
    time_dilation: f32,
) -> ImprovedTerseObjectUpdate {
    ImprovedTerseObjectUpdate {
        region_data: RegionData {
            region_handle,
            time_dilation: ferroan_types::float_zero_one_to_u16(time_dilation),
        },
        object_data,
        omitted_trailing_blocks: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(id: u32) -> ([u8; AVATAR_TERSE_LEN], Vec<u8>) {
        let mut out = [0u8; AVATAR_TERSE_LEN];
        out[0..4].copy_from_slice(&id.to_le_bytes());
        (out, Vec::new())
    }

    /// The list keeps its order, `You` and `Prey`, and an empty list still
    /// writes both counts.
    #[test]
    fn a_minimap_list_keeps_its_order_and_indexes() {
        let first = uuid::Uuid::from_u128(1);
        let second = uuid::Uuid::from_u128(2);
        let message = coarse_update(&[[128, 128, 6], [131, 40, 0]], 1, -1, &[first, second]);
        assert_eq!(message.location[1].x, 131);
        assert_eq!(message.location[1].y, 40);
        assert_eq!((message.index.you, message.index.prey), (1, -1));
        assert_eq!(message.agent_data[0].agent_id, first);
        assert_eq!(message.agent_data[1].agent_id, second);
        let empty = coarse_update(&[], -1, -1, &[]);
        let mut writer = ferroan_protocol::Writer::new();
        ferroan_protocol::Msg::encode_body(&empty, &mut writer);
        assert_eq!(writer.buf, [0, 0xff, 0xff, 0xff, 0xff, 0]);
    }

    fn anim(animation: u128, sequence: i32, object_id: uuid::Uuid) -> crate::Anim {
        crate::Anim {
            animation: uuid::Uuid::from_u128(animation),
            object_id,
            sequence,
        }
    }

    /// The three `AvatarAnimation` packets C# sent the walker in
    /// `fixtures/walk/walk.cap` (`STAND` 1, `WALK`, `STAND`), each built again
    /// from its own set and framed with the captured header, sequence and
    /// acks, are the captured datagram byte for byte. Each default names the
    /// agent (or nothing), so its own viewer gets no objects.
    #[test]
    fn the_csharp_walk_animation_packets_are_built_byte_for_byte() {
        use ferroan_protocol::{Msg, Writer, parse_packet, reencode_datagram};
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/walk/walk.cap");
        let records = ferroan_capture::read_capture(&std::fs::read(path).unwrap()).unwrap();
        let mut built = 0;
        for record in records
            .iter()
            .filter(|record| record.kind == ferroan_capture::Kind::UdpOut)
        {
            let packet = parse_packet(&record.bytes).unwrap();
            if packet.id != AvatarAnimation::ID {
                continue;
            }
            // The capture re-encodes as it is before anything is built from it.
            assert_eq!(reencode_datagram(&record.bytes).unwrap(), record.bytes);
            let sent = packet.decode::<AvatarAnimation>().unwrap();
            assert!(sent.animation_source_list.is_empty());
            assert!(sent.physical_avatar_event_list.is_empty());
            let agent = sent.sender.id;
            let set: Vec<crate::Anim> = sent
                .animation_list
                .iter()
                .map(|block| crate::Anim {
                    animation: block.anim_id,
                    object_id: agent,
                    sequence: block.anim_sequence_id,
                })
                .collect();
            let message = avatar_animation(agent, agent, &set);
            let mut payload = Writer::new();
            AvatarAnimation::ID.encode(&mut payload.buf);
            message.encode_body(&mut payload);
            let mut datagram = Vec::new();
            ferroan_protocol::packet::build_raw(
                &payload.buf,
                AvatarAnimation::ZEROCODED,
                packet.sequence,
                true,
                packet.resent(),
                &packet.acks,
                &mut datagram,
            );
            assert_eq!(datagram, record.bytes);
            built += 1;
        }
        assert_eq!(built, 3);
    }

    /// `SendAnimations` to the agent's own viewer: the animations that name
    /// another object first, then the rest (the agent or nil), each group in
    /// set order, and the objects of the first group. Any other viewer gets
    /// the set in order and no objects.
    #[test]
    fn its_own_viewer_gets_the_object_animations_first_with_their_objects() {
        let agent = uuid::Uuid::from_u128(10);
        let viewer = uuid::Uuid::from_u128(11);
        let object = uuid::Uuid::from_u128(12);
        let other = uuid::Uuid::from_u128(13);
        let set = [
            anim(1, 5, agent),
            anim(2, 6, object),
            anim(3, 7, uuid::Uuid::nil()),
            anim(4, 8, other),
        ];
        let own = avatar_animation(agent, agent, &set);
        assert_eq!(own.sender.id, agent);
        let order: Vec<(u128, i32)> = own
            .animation_list
            .iter()
            .map(|block| (block.anim_id.as_u128(), block.anim_sequence_id))
            .collect();
        assert_eq!(order, [(2, 6), (4, 8), (1, 5), (3, 7)]);
        let objects: Vec<_> = own
            .animation_source_list
            .iter()
            .map(|block| block.object_id)
            .collect();
        assert_eq!(objects, [object, other]);
        assert!(own.physical_avatar_event_list.is_empty());

        let seen = avatar_animation(viewer, agent, &set);
        let order: Vec<(u128, i32)> = seen
            .animation_list
            .iter()
            .map(|block| (block.anim_id.as_u128(), block.anim_sequence_id))
            .collect();
        assert_eq!(order, [(1, 5), (2, 6), (3, 7), (4, 8)]);
        assert!(seen.animation_source_list.is_empty());
        // Every block count is written: one animation, then two empty lists.
        let mut writer = ferroan_protocol::Writer::new();
        ferroan_protocol::Msg::encode_body(
            &avatar_animation(viewer, agent, &set[..1]),
            &mut writer,
        );
        let mut expected = agent.as_bytes().to_vec();
        expected.push(1);
        expected.extend_from_slice(uuid::Uuid::from_u128(1).as_bytes());
        expected.extend_from_slice(&5i32.to_le_bytes());
        expected.extend_from_slice(&[0, 0]);
        assert_eq!(writer.buf, expected);
    }

    #[test]
    fn kills_go_two_hundred_to_a_packet_in_order() {
        let ids: Vec<u32> = (1..=401).collect();
        let packets = kill_packets(&ids);
        assert_eq!(
            packets
                .iter()
                .map(|packet| packet.object_data.len())
                .collect::<Vec<_>>(),
            [200, 200, 1]
        );
        assert_eq!(packets[2].object_data[0].id, 401);
        assert_eq!(kill_packets(&[7])[0].object_data[0].id, 7);
        assert!(kill_packets(&[]).is_empty());
    }

    #[test]
    fn eighteen_blocks_fit_one_packet_and_the_nineteenth_starts_another() {
        let blocks: Vec<_> = (0..40).map(block).collect();
        let packets = terse_packets(7, &blocks[..18], 1.0);
        assert_eq!(packets.len(), 1);
        assert_eq!(packets[0].object_data.len(), 18);
        let packets = terse_packets(7, &blocks[..19], 1.0);
        assert_eq!(
            packets
                .iter()
                .map(|packet| packet.object_data.len())
                .collect::<Vec<_>>(),
            [18, 1]
        );
        let packets = terse_packets(7, &blocks, 1.0);
        assert_eq!(
            packets
                .iter()
                .map(|packet| packet.object_data.len())
                .collect::<Vec<_>>(),
            [18, 18, 4]
        );
        // Order is kept across packets.
        let ids: Vec<u32> = packets
            .iter()
            .flat_map(|packet| &packet.object_data)
            .map(|object| u32::from_le_bytes(object.data[0..4].try_into().unwrap()))
            .collect();
        assert_eq!(ids, (0..40).collect::<Vec<_>>());
        assert!(terse_packets::<[u8; AVATAR_TERSE_LEN], Vec<u8>>(7, &[], 1.0).is_empty());
    }

    /// The last hop that puts a texture section on the wire (Q604): a prim
    /// block paired with a section emits that section in its own `ObjectData`,
    /// and the section's bytes are counted in the `MAX_PAYLOAD` split, so the
    /// boundary lands where the charged bytes put it. Nothing else in the
    /// crate reaches either half. Every other `terse_packets` call in this file
    /// is given `block(id)`, a 60-byte avatar block whose texture half is
    /// empty, which takes the `AVATAR_BLOCK_BYTES` arm and never reads
    /// `texture.len()`, and the region's end-to-end test stops at
    /// `TaskPackets.terse`, which is this function's input rather than its
    /// output. Reverting the copy to `Vec::new()`, or the charge to
    /// `1 + bytes.len() + 2`, leaves the whole suite green.
    ///
    /// The arithmetic: `MAX_PAYLOAD` is 1200 and `FIRST_BLOCK_AT` is 18, so a
    /// 44-byte block behind a 64-byte section is charged 1 + 44 + 2 + 64 = 111
    /// and the eleventh crosses the limit, leaving ten in the first packet. The
    /// flat 47 that dropping the section's bytes would charge reaches only 582
    /// by the twelfth and keeps all twelve in one packet, so the split below is
    /// what tells the two apart.
    #[test]
    fn a_textured_prim_block_carries_its_section_and_is_charged_for_it() {
        let section = vec![5u8; 64];
        let blocks: Vec<([u8; 44], Vec<u8>)> = (0..12u32)
            .map(|id| {
                let mut data = [9u8; 44];
                data[0..4].copy_from_slice(&id.to_le_bytes());
                (data, section.clone())
            })
            .collect();

        let packets = terse_packets(7, &blocks, 1.0);
        assert_eq!(
            packets
                .iter()
                .map(|packet| packet.object_data.len())
                .collect::<Vec<_>>(),
            [10, 2],
            "the section's bytes are charged, so the boundary moves"
        );
        // The ids keep their order across the boundary, and both packets carry
        // the section into the emitted `ObjectData`.
        let ids: Vec<u32> = packets
            .iter()
            .flat_map(|packet| &packet.object_data)
            .map(|object| u32::from_le_bytes(object.data[0..4].try_into().unwrap()))
            .collect();
        assert_eq!(ids, (0..12).collect::<Vec<_>>());
        assert_eq!(packets[0].object_data[0].texture_entry, section);
        assert_eq!(packets[0].object_data[9].texture_entry, section);
        assert_eq!(packets[1].object_data[0].texture_entry, section);
        assert_eq!(packets[1].object_data[1].texture_entry, section);
    }

    /// The pin's improved-terse block for the recorded textured prim, written
    /// the way the template writes it, is byte for byte the recording's
    /// (Q604): the `Data` variable writes the size byte and the 44-byte
    /// block, and the `TextureEntry` variable writes the section behind its
    /// `u16` count. The random asset id is the recording's token on both
    /// sides, so what is compared here is the encoder against the pin's
    /// `CreatePartImprovedTerseBlock`.
    #[test]
    fn the_recorded_improved_terse_texture_block_encodes_byte_for_byte() {
        let document: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fixtures/dynamic-texture/record.json"
        ))
        .expect("the dynamic texture recording parses");
        let case = document["cases"]
            .as_array()
            .expect("the cases array")
            .iter()
            .find(|case| case["name"].as_str() == Some("vector_data_all_sides"))
            .expect("the recording carries the wire case");
        let wire = &case["wire"];
        let hex = |text: &str| -> Vec<u8> {
            assert!(
                text.len().is_multiple_of(2),
                "the recorded hex has a half byte"
            );
            (0..text.len() / 2)
                .map(|index| {
                    u8::from_str_radix(&text[index * 2..index * 2 + 2], 16).expect("a hex byte")
                })
                .collect()
        };
        let block = hex(wire["block_hex"].as_str().expect("the block hex"));
        let section = hex(wire["texture_section_hex"]
            .as_str()
            .expect("the section hex"));
        assert_eq!(block.len(), 44, "the block is the pin's 44 bytes");
        assert_eq!(wire["size_byte"].as_u64(), Some(44), "the size byte");
        // The section: the u16 total length, the u32 length, the entry.
        let totlen = u16::from_le_bytes(section[0..2].try_into().expect("totlen"));
        let len = u32::from_le_bytes(section[2..6].try_into().expect("len"));
        assert_eq!(totlen as usize, len as usize + 4, "the pin's totlen");
        assert_eq!(section.len(), 6 + len as usize, "the section's length");
        let payload = section[6..].to_vec();

        // The template's write of the same block: variable 1 behind its u8
        // count, variable 2 behind its u16 count.
        let mut expected = vec![44u8];
        expected.extend_from_slice(&block);
        expected.extend_from_slice(&section);

        let data = ObjectData {
            data: block,
            texture_entry: {
                let mut out = Vec::with_capacity(4 + payload.len());
                out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
                out.extend_from_slice(&payload);
                out
            },
        };
        let mut writer = ferroan_protocol::Writer::new();
        data.encode(&mut writer);
        assert_eq!(writer.buf, expected);
    }

    /// Each stored ratio's region word is `FloatZeroOneToushort` of that ratio.
    #[test]
    fn packet_words_match_the_recorded_dilation() {
        let text = std::fs::read_to_string(fixture()).expect("wire");
        assert!(text.starts_with("format 1\n"));
        assert!(text.contains("method FloatZeroOneToushort\n"));
        let wire = crate::AvatarWire::standing(uuid::Uuid::from_u128(1), 1, "A", "B");
        let mut saw_ratio = false;
        let mut lines = text.lines();
        while let Some(line) = lines.next() {
            let Some(bits) = line.strip_prefix("dilation ") else {
                continue;
            };
            let word_line = lines.next().unwrap_or_else(|| panic!("wire after {bits}"));
            let word = word_line
                .strip_prefix("wire ")
                .unwrap_or_else(|| panic!("wire {word_line}"));
            let dilation = f32::from_bits(u32::from_str_radix(bits, 16).expect("dilation"));
            let encoded = ferroan_types::float_zero_one_to_u16(dilation);
            assert_eq!(format!("{encoded:04X}"), word, "{bits}");
            let packets = terse_packets(1, &[block(1)], dilation);
            assert_eq!(packets[0].region_data.time_dilation, encoded);
            let update = wire.object_update(1, [0.0; 3], [0.0; 3], dilation);
            assert_eq!(update.region_data.time_dilation, encoded);
            saw_ratio = true;
        }
        assert!(saw_ratio);
        for line in text.lines().filter_map(|line| line.strip_prefix("value ")) {
            let (bits, word) = line.split_once(" wire ").expect("clamp");
            let dilation = if bits == "nan" {
                f32::NAN
            } else {
                f32::from_bits(u32::from_str_radix(bits, 16).expect("clamp bits"))
            };
            let encoded = ferroan_types::float_zero_one_to_u16(dilation);
            assert_eq!(format!("{encoded:04X}"), word, "{bits}");
        }
    }

    fn fixture() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/jolt-file/note-dilation/wire.txt")
    }

    /// Pin8 writes an empty `AlertInfo` and nothing after it.
    #[test]
    fn a_denied_rez_alert_writes_an_empty_info_block() {
        let text = "You cannot create objects here.";
        let message = alert_message(text);
        assert_eq!(message.omitted_trailing_blocks, 0);
        assert!(message.alert_info.is_empty());
        let mut writer = ferroan_protocol::Writer::new();
        ferroan_protocol::Msg::encode_body(&message, &mut writer);
        let body = str_field(text);
        let mut expect = Vec::new();
        expect.push(body.len() as u8);
        expect.extend_from_slice(&body);
        expect.push(0);
        assert_eq!(writer.buf, expect);
    }

    /// The recorded byte rule: `fixtures/alert-bytes/str2bytes.txt`, written by
    /// `tools/alert-bytes-oracle` from the OpenMetaverse 1.2.9 assembly (1.2.0.0)
    /// the pin references. Each case is its input's UTF-8 hex and the exact
    /// bytes the assembly returned for it; `-` is the empty field.
    fn alert_bytes_recording() -> Vec<(String, String, Vec<u8>)> {
        let recording = include_str!("../../../fixtures/alert-bytes/str2bytes.txt");
        assert!(
            recording.starts_with("env openmetaverse=1.2.0.0\n"),
            "the recording is not the 1.2.9 assembly's"
        );
        recording
            .lines()
            .filter_map(|line| line.strip_prefix("case "))
            .map(|rest| {
                let (name, fields) = rest
                    .split_once(" in=")
                    .expect("case line without an input field");
                let (in_hex, out_hex) = fields
                    .split_once(" out=")
                    .unwrap_or_else(|| panic!("case {name} without an output field: {fields}"));
                let input = String::from_utf8(alert_bytes_hex(in_hex)).unwrap_or_else(|error| {
                    panic!("case {name}'s recorded input is not UTF-8: {error}")
                });
                let out = if out_hex == "-" {
                    Vec::new()
                } else {
                    alert_bytes_hex(out_hex)
                };
                (name.to_owned(), input, out)
            })
            .collect()
    }

    fn alert_bytes_hex(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|i| {
                u8::from_str_radix(&hex[i..i + 2], 16)
                    .unwrap_or_else(|error| panic!("bad hex {hex}: {error}"))
            })
            .collect()
    }

    /// The recorded bytes for one case, with the case's recorded input checked
    /// against the text the caller feeds, so no case can answer for a
    /// different one.
    fn alert_bytes_case(name: &str, input: &str) -> Vec<u8> {
        let (_, recorded_input, out) = alert_bytes_recording()
            .into_iter()
            .find(|(case, _, _)| case == name)
            .unwrap_or_else(|| panic!("the recording carries no case {name}"));
        assert_eq!(
            recorded_input, input,
            "case {name}'s recorded input is not the test's"
        );
        out
    }

    /// P3.61 (Q181): `SendAgentAlertMessage` (LLClientView.cs 3232–3243) —
    /// the "/" that shows the message in the viewer's top-right box unless it
    /// is modal or already carries one of the special formats; the receiving
    /// viewer's own agent id; and the byte rule as the recording carries it
    /// (`fixtures/alert-bytes/str2bytes.txt`, written by
    /// `tools/alert-bytes-oracle` from the pin's OpenMetaverse 1.2.9
    /// assembly): the field's exact bytes for the row's own alert and for the
    /// two long forms whose content cuts at the bound.
    #[test]
    fn the_agent_alert_applies_the_slash_rule_the_agent_id_and_the_bound() {
        let agent = uuid::Uuid::from_u128(7);
        let text = "Object was too complex to be made physical: (4 of 3 convex hulls)";
        let alert = agent_alert(agent, text, false);
        assert_eq!(alert.agent_data.agent_id, agent);
        assert!(!alert.alert_data.modal);
        assert_eq!(
            alert.alert_data.message,
            alert_bytes_case("row-alert", &format!("/{text}"))
        );
        // The formats the aware modules send ride as they are.
        for special in [
            "ALERT: look",
            "NOTIFY: look",
            "Home position set.",
            "You died and have been teleported to your home location",
        ] {
            let alert = agent_alert(agent, special, false);
            assert_eq!(
                ferroan_protocol::field_str(&alert.alert_data.message),
                special
            );
        }
        // A modal message takes no slash.
        let alert = agent_alert(agent, text, true);
        assert!(alert.alert_data.modal);
        assert_eq!(ferroan_protocol::field_str(&alert.alert_data.message), text);
        // The bound at the two long forms the recording carries: "/" plus 300
        // two-byte characters keeps 126 of them — the 127th straddles byte 254
        // and is dropped whole — and "/" plus 300 ASCII characters keeps 253,
        // every byte of the run being a cut point.
        let long = format!("/{}", "é".repeat(300));
        let alert = agent_alert(agent, &long, true);
        assert_eq!(
            alert.alert_data.message,
            alert_bytes_case("slash-mb-long", &long)
        );
        let ascii = format!("/{}", "a".repeat(300));
        let alert = agent_alert(agent, &ascii, true);
        assert_eq!(
            alert.alert_data.message,
            alert_bytes_case("slash-a-long", &ascii)
        );
    }

    /// P3.61 (Q181): the byte rule at every edge the recording carries
    /// (`fixtures/alert-bytes/str2bytes.txt`, written by
    /// `tools/alert-bytes-oracle` from the pin's OpenMetaverse 1.2.9
    /// assembly): the first NUL stops the text, a character straddling the
    /// 254-byte content bound is dropped whole, and empty content is the
    /// empty field — not a lone terminator, against the wrapper's own doc
    /// comments, which claim both.
    #[test]
    fn the_agent_alert_byte_rule_holds_at_every_edge_of_the_recording() {
        let agent = uuid::Uuid::from_u128(7);
        // Empty content is an empty field; non-modal empty text still gains
        // its slash and is one byte plus the terminator.
        let alert = agent_alert(agent, "", true);
        assert_eq!(alert.alert_data.message, alert_bytes_case("empty", ""));
        let alert = agent_alert(agent, "", false);
        assert_eq!(alert.alert_data.message, alert_bytes_case("slash", "/"));
        // A NUL stops the text: what follows it never reaches the wire, in
        // either mode — the modal text as it is, the non-modal with its
        // slash in front.
        let alert = agent_alert(agent, "a\0b", true);
        assert_eq!(
            alert.alert_data.message,
            alert_bytes_case("embedded-nul-short", "a\0b")
        );
        let alert = agent_alert(agent, "a\0b", false);
        assert_eq!(
            alert.alert_data.message,
            alert_bytes_case("slash-embedded-nul-short", "/a\0b")
        );
        // A two-byte character straddling the bound is dropped whole: 127
        // a's and 63 of the 65 é's — 253 content bytes, a 254-byte field.
        let straddle = format!("{}{}", "a".repeat(127), "é".repeat(65));
        let alert = agent_alert(agent, &straddle, true);
        assert_eq!(
            alert.alert_data.message,
            alert_bytes_case("mb-straddle", &straddle)
        );
        // A four-byte character starting at byte 253 is dropped whole too:
        // the 253 a's and the terminator.
        let emoji = format!("{}😀", "a".repeat(253));
        let alert = agent_alert(agent, &emoji, true);
        assert_eq!(
            alert.alert_data.message,
            alert_bytes_case("emoji-straddle", &emoji)
        );
        // The special formats exactly as the pin spells them (LLClientView.cs
        // 3237): each near-miss gains the slash, each exact format does not.
        for near_miss in [
            "ALERT:x",
            "NOTIFY:x",
            "Home position set",
            "You died and have been teleported to your home location.",
        ] {
            let alert = agent_alert(agent, near_miss, false);
            assert_eq!(
                ferroan_protocol::field_str(&alert.alert_data.message),
                format!("/{near_miss}")
            );
        }
        for exact in [
            "ALERT: x",
            "NOTIFY: x",
            "Home position set.",
            "You died and have been teleported to your home location",
        ] {
            let alert = agent_alert(agent, exact, false);
            assert_eq!(
                ferroan_protocol::field_str(&alert.alert_data.message),
                exact
            );
        }
    }

    /// P3.61 (Q181): every case the recording carries — the ASCII saturation
    /// at and past the bound, the lone NUL, the exact-255 two-byte input,
    /// the leading two-byte character, the long NUL tail and every slash
    /// form — fed through the port's modal path, where the text goes to the
    /// byte rule as it is, must come back with the recorded bytes exactly.
    #[test]
    fn the_agent_alert_matches_the_recording_at_every_case_it_carries() {
        let agent = uuid::Uuid::from_u128(7);
        let recording = alert_bytes_recording();
        assert_eq!(recording.len(), 19, "the recording's case count");
        for (name, input, out) in &recording {
            let alert = agent_alert(agent, input, true);
            assert_eq!(&alert.alert_data.message, out, "case {name}");
        }
    }

    /// Q73: `SendAgentAlertMessage(text, false)` (`LLClientView.cs`
    /// 3232–3244) gains a leading slash unless the text already carries one of
    /// the special formats, and the text is `Util.StringToBytes256`: the 255
    /// cap includes the terminator.
    #[test]
    fn the_agent_alert_gains_a_slash_unless_the_text_already_carries_one() {
        let agent = uuid::Uuid::from_u128(7);
        let text = "Unable to rez: could not find asset 00000000-0000-0000-0000-000000000041 for item Inventory Name";
        let message = agent_alert_message(agent, text);
        assert_eq!(message.agent_data.agent_id, agent);
        assert!(!message.alert_data.modal);
        assert_eq!(
            message.alert_data.message,
            crate::arrival::string_to_bytes(&format!("/{text}"), 255)
        );
        for plain in [
            "ALERT: an alert",
            "NOTIFY: a notification",
            "Home position set.",
            "You died and have been teleported to your home location",
        ] {
            let message = agent_alert_message(agent, plain);
            assert_eq!(
                message.alert_data.message,
                crate::arrival::string_to_bytes(plain, 255),
                "{plain}"
            );
        }
        // The slash counts against the cap: 254 bytes of text plus the NUL.
        let long = "x".repeat(300);
        let message = agent_alert_message(agent, &long);
        assert_eq!(message.alert_data.message.len(), 255);
        assert!(message.alert_data.message.starts_with(b"/xxx"));
        assert_eq!(message.alert_data.message[254], 0);
    }

    /// Q691 (P5.75b): `SendAlertMessage`'s field is the same
    /// `Util.StringToBytes256` the agent alert's is
    /// (`LLClientView.cs` 3189, `Util.cs` 2880–2883), and the remote-admin
    /// methods put caller-controlled text through it: the field stops at the
    /// text's first NUL, is cut at 254 bytes on a character boundary, carries
    /// its terminator only with content, and is empty for empty content.
    #[test]
    fn the_alert_message_carries_the_pinned_255_byte_field() {
        // The short texts every caller sent before this row are unchanged:
        // the terminator and the content are all the pinned rule adds.
        assert_eq!(alert_message("abc").alert_data.message, b"abc\0");
        // The content stops at the first NUL, terminator included.
        assert_eq!(
            alert_message("abc\0def").alert_data.message,
            b"abc\0",
            "the text after the first NUL never reaches the wire"
        );
        // The whole field is at most 255 bytes: 254 of content and the
        // terminator, and a longer message loses its tail.
        let long = alert_message(&"x".repeat(300)).alert_data.message;
        assert_eq!(long.len(), 255);
        assert_eq!(long[254], 0, "the terminator closes the cut field");
        assert!(long.iter().take(254).all(|byte| *byte == b'x'));
        // The cut lands on a character boundary: a two-byte character that
        // would straddle byte 254 is dropped whole, and the field stays
        // valid UTF-8 up to its terminator. Byte 254 here is the second byte
        // of the é, so the content ends at 253 and the field is 254 bytes.
        let straddling = "x".repeat(253) + "é" + &"y".repeat(50);
        let multibyte = alert_message(&straddling).alert_data.message;
        assert_eq!(multibyte.len(), 254);
        assert!(multibyte.iter().take(253).all(|byte| *byte == b'x'));
        assert_eq!(multibyte[253], 0, "the straddling character is cut whole");
        let boundary = "x".repeat(254) + "é" + &"y".repeat(50);
        let kept = alert_message(&boundary).alert_data.message;
        assert_eq!(kept.len(), 255, "254 content bytes plus the terminator");
        assert_eq!(kept[254], 0);
        // Empty content is the empty field the pin emits, not a lone
        // terminator — the same boundary the agent alert's probe read.
        assert!(alert_message("").alert_data.message.is_empty());
        // The AlertInfo block stays empty and nothing follows it.
        let message = alert_message("one alert");
        assert!(message.alert_info.is_empty());
        assert_eq!(message.omitted_trailing_blocks, 0);
    }

    /// Q726: `restart_notice` is the `RestartModule.DoOneNotice` countdown
    /// notice. The LLSD XML grammar is `ferroan-llsd`'s and tested there; this
    /// pins the notice's own assembly — both message fields carry
    /// `RegionRestartSeconds`, the one `AlertInfo` block is filled, and its
    /// `ExtraParams` are the `{NAME, SECONDS}` document in the pin's insertion
    /// order, NAME before SECONDS, each field cut at the same 255-byte bound
    /// every other `StringToBytes256` field takes. A capture of a real
    /// `RegionRestartSeconds` packet to compare the bytes against is pending
    /// (AGENTS.md §7); none exists at the pin.
    #[test]
    fn the_restart_notice_fills_the_alert_and_its_llsd_extra_params() {
        let notice = restart_notice("Test Region", 120);
        // Both message fields carry the id, NUL-terminated like every field.
        assert_eq!(notice.alert_data.message, b"RegionRestartSeconds\0");
        assert_eq!(notice.alert_info.len(), 1, "the one filled AlertInfo block");
        assert_eq!(notice.alert_info[0].message, b"RegionRestartSeconds\0");
        // The ExtraParams are the LLSD XML of {NAME, SECONDS}, NAME first.
        let xml = String::from_utf8_lossy(&notice.alert_info[0].extra_params);
        let name_at = xml
            .find("<key>NAME</key>")
            .expect("the NAME key is written");
        let seconds_at = xml
            .find("<key>SECONDS</key>")
            .expect("the SECONDS key is written");
        assert!(
            name_at < seconds_at,
            "NAME is added before SECONDS, as the pin's two osd.Add calls place them"
        );
        assert!(xml.contains("<string>Test Region</string>"), "{xml}");
        assert!(xml.contains("<integer>120</integer>"), "{xml}");
        // The whole ExtraParams field obeys the 255-byte bound, so a region
        // name long enough to overflow the XML truncates it at 254 bytes plus
        // the terminator, exactly as `alert_message`'s content field does.
        let long = restart_notice(&"r".repeat(300), 5);
        let long_xml = &long.alert_info[0].extra_params;
        assert_eq!(
            long_xml.len(),
            255,
            "the bound cuts the XML at 254 bytes + NUL"
        );
        assert_eq!(long_xml[254], 0, "the terminator closes the cut field");
    }

    /// Q73: the alert the rez sends is the pinned capture's packet shape.
    /// `fixtures/oracle/packet/AgentAlertMessage.bin` (OpenMetaverse oracle,
    /// Pin10 template) fixes the message number and framing — `ff ff 00 87`,
    /// Low(135), reliable, unencoded — and the body layout the typed decode
    /// reads: the agent id, one modal octet, and a message field with a
    /// one-byte length. `LLClientView.cs` 3232–3244 at Pin10 assigns
    /// `AlertData.Modal = modal` and `AlertData.Message =
    /// Util.StringToBytes256(message)` (`Source/OpenSim.Framework/Util.cs`
    /// 2866–2883, `Utils.StringToBytes(str, 255)`). The capture's sample is
    /// modal with a three-byte message; every rez alert Ferroan sends is
    /// non-modal — every call site passes `false` — so the test also pins the
    /// one octet that differs.
    #[test]
    fn the_agent_alert_matches_the_captured_packet_shape() {
        use ferroan_protocol::{Msg, MsgId, PacketFlags, Writer, build_packet, parse_packet};
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/oracle/packet/AgentAlertMessage.bin"
        );
        let bytes = std::fs::read(path).unwrap();
        let packet = parse_packet(&bytes).unwrap();
        // Category and reliability come from the capture's own header.
        assert_eq!(packet.id, <AgentAlertMessage as Msg>::ID);
        assert_eq!(packet.id, MsgId::Low(135));
        assert_eq!(packet.flags & PacketFlags::ZEROCODED, 0, "unencoded");
        assert_ne!(packet.flags & PacketFlags::RELIABLE, 0, "reliable");
        // The body layout the typed decode reads.
        let captured = AgentAlertMessage::decode(&packet.body).unwrap();
        assert_eq!(
            captured.agent_data.agent_id,
            uuid::Uuid::parse_str("00112233-4455-6677-8899-aabbccddeeff").unwrap()
        );
        assert!(captured.alert_data.modal, "the capture's sample is modal");
        assert_eq!(captured.alert_data.message, vec![0x11, 0x22, 0x33]);
        // The whole capture, rebuilt through the typed encoder and the same
        // framing rules, is the capture byte for byte.
        let mut rebuilt = Vec::new();
        build_packet(
            &captured,
            packet.sequence,
            packet.flags & PacketFlags::RELIABLE != 0,
            packet.flags & PacketFlags::RESENT != 0,
            &packet.acks,
            &mut rebuilt,
        )
        .unwrap();
        assert_eq!(rebuilt, bytes, "the capture re-encodes byte for byte");
        // The modal octet is the only byte that flips: with `modal` false the
        // encoding differs from the capture at exactly one position, sixteen
        // into the body — past the agent id and nothing else.
        let mut flipped = captured.clone();
        flipped.alert_data.modal = false;
        let mut body = Writer::new();
        flipped.encode_body(&mut body);
        let differs: Vec<usize> = body
            .buf
            .iter()
            .zip(&packet.body)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(differs, vec![16], "the modal octet is the only difference");
        // What the rez sends: the same shape, non-modal, the agent named, and
        // the message the slash rule and the 255 cap produce.
        let agent = uuid::Uuid::from_u128(7);
        let text = "Unable to rez: could not find asset 00000000-0000-0000-0000-000000000052 for item Inv Box";
        let message = agent_alert_message(agent, text);
        assert!(!message.alert_data.modal);
        assert_eq!(message.agent_data.agent_id, agent);
        assert_eq!(
            message.alert_data.message,
            crate::arrival::string_to_bytes(&format!("/{text}"), 255)
        );
        assert!(message.alert_data.message.len() <= 255);
        // The whole packet the circuit frames: the agent id, the modal octet,
        // the one-byte length and the message; it decodes back to itself.
        let mut encoded = Writer::new();
        message.encode_body(&mut encoded);
        assert_eq!(
            encoded.buf.len(),
            18 + message.alert_data.message.len(),
            "sixteen agent bytes, the modal octet, the length byte"
        );
        assert_eq!(encoded.buf[16], 0, "non-modal");
        assert_eq!(&encoded.buf[18..], message.alert_data.message.as_slice());
        assert_eq!(AgentAlertMessage::decode(&encoded.buf).unwrap(), message);
    }
}
