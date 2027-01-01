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
// Also cited, under its own notice (MPL-2.0):
//   Addons/os-webrtc-janus/WebRtcVoiceRegionModule/NonSpatial/AdhocChatMembership.cs.
//
// Ported to Rust for Ferroan from
//   Addons/os-webrtc-janus/WebRtcVoiceRegionModule/NonSpatial/AdhocChatMembership.cs
//   Addons/OpenSim.Addons.Groups/GroupsMessagingModule.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   Source/OpenSim.Framework/GridInstantMessage.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The four instant-message dialogs a group chat session turns on, and the one
//! packet the circuit posts for them (Q753, P5.23c).
//!
//! The viewer packs them as UDP instant messages, not as a capability call:
//! `LLIMModel::sendLeaveSession` packs `IM_SESSION_LEAVE` through
//! `pack_instant_message` and `sendReliableMessage`
//! (`llimview.cpp` 2161-2180, recorded in the pin's own
//! `Addons/os-webrtc-janus/WebRtcVoiceRegionModule/NonSpatial/AdhocChatMembership.cs`
//! 39-43). They therefore arrive on the `ImprovedInstantMessage` packet the
//! inventory-transfer dialogs already ride, and the dialog switch in
//! `circuit.rs` is where they are read.
//!
//! The values are `InstantMessageDialog`, measured by reflecting the deployed
//! enumeration rather than trusting either name (`AdhocChatMembership.cs`
//! 12-23, asserted at `AdhocChatLifecycleTests.cs`):
//!
//! | value | `InstantMessageDialog` | viewer name |
//! | --- | --- | --- |
//! | 13 | `SessionAdd` | `IM_SESSION_INVITE` |
//! | 15 | `SessionGroupStart` | `IM_SESSION_GROUP_START` |
//! | 17 | `SessionSend` | `IM_SESSION_SEND` |
//! | 18 | `SessionDrop` | `IM_SESSION_LEAVE` |
//!
//! 14 (`SessionOfflineAdd`) and 16 (`SessionCardlessStart`) are not the
//! groups module's: a cardless start is an ad-hoc conference, which the pin's
//! own test holds is not this module's to deliver
//! (`GroupsMessagingSessionSendTests.cs` 43-48).
//!
//! A bare `GroupsMessagingModule.cs` below is the V2 addon,
//! `Addons/OpenSim.Addons.Groups/GroupsMessagingModule.cs`. The pin also
//! carries a Flotsam file of the same name under
//! `Source/OpenSim.Region.OptionalModules/Avatar/XmlRpcGroups/`, and the two
//! are not the same module: the Flotsam one has a third dialog arm and
//! rewrites `im.dialog`, which the V2 one does not. That is
//! [TB444](../../../docs/tranquillity-bugs/tb444-v2-group-chat-has-two-cases-no-packet-reaches.md).

use uuid::Uuid;

/// `InstantMessageDialog.SessionAdd` — the viewer's `IM_SESSION_INVITE`. The
/// pin's `ProcessMessageFromGroupSession` reads it at
/// `GroupsMessagingModule.cs` 560-562. No viewer ever packs it: every
/// occurrence in the tree is a viewer-side session type, and nothing sends it
/// (`AdhocChatMembership.cs` 25-31).
pub const DIALOG_SESSION_ADD: u8 = 13;
/// `InstantMessageDialog.SessionGroupStart`. The arm at
/// `GroupsMessagingModule.cs` 659-682.
pub const DIALOG_SESSION_GROUP_START: u8 = 15;
/// `InstantMessageDialog.SessionSend`. The arm at
/// `GroupsMessagingModule.cs` 685-724, and the only dialog
/// `ProcessMessageFromGroupSession` (550-597) ever sees at this pin.
pub const DIALOG_SESSION_SEND: u8 = 17;
/// `InstantMessageDialog.SessionDrop` — the viewer's `IM_SESSION_LEAVE`. The
/// arm at `GroupsMessagingModule.cs` 564-566.
pub const DIALOG_SESSION_DROP: u8 = 18;

/// True for one of the four dialogs the module acts on. The instant-message
/// handler reads nine: these four and the inventory-transfer module's five
/// (4, 5, 6, 10 and 11, in the two arms `circuit.rs` reads them in). A dialog
/// outside the nine posts nothing, as the pin's `switch` falls through for
/// them.
pub fn is_session_dialog(dialog: u8) -> bool {
    matches!(
        dialog,
        DIALOG_SESSION_ADD | DIALOG_SESSION_GROUP_START | DIALOG_SESSION_SEND | DIALOG_SESSION_DROP
    )
}

/// One inbound chat-session packet, as `HandlerImprovedInstantMessage`
/// (`LLClientView.cs` 9126-9149 at Pin10) builds the `GridInstantMessage` from:
/// the four fields Q753's (P5.23c) module reads before it decides anything, and
/// the six Q754's (P5.23g) `SendMessageToGroup` (289-427) and the delivery at
/// 584 carry to the recipient.
///
/// The grid fields the pin's own scene constructor stamps are not here, because
/// the circuit does not know them: `ParentEstateID` and `RegionID`
/// (`GridInstantMessage.cs` 95-99) and the `timestamp` 9146's `addTimestamp`
/// writes. The region reads those three where it builds the message.
/// P5.23h's `OnGridInstantMessage` (454-548) reads `fromGroup` and `RegionID`
/// and is the row that would add the last of them.
///
/// The six are the same six `ferroan_scene`'s `inventory_transfer::ResponsePacket`
/// carries for the inventory dialogs, read off the same block by the same
/// switch, and each is cited to the line of 9135-9146 that reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct Packet {
    /// The dialog byte, one of the four [`is_session_dialog`] admits.
    pub dialog: u8,
    /// `im.fromAgentID`: the avatar the viewer says sent it. Built from
    /// `AgentData.AgentID` (9136), the id the circuit already matched against
    /// this connection, and not from a field a sender could put in the block.
    pub from_agent: Uuid,
    /// `im.toAgentID`: for a session packet the session id itself, not an
    /// avatar — the viewer addresses the group. `MessageBlock.ToAgentID`
    /// (9138).
    pub to_agent: Uuid,
    /// `im.imSessionID`: the group whose chat session this is.
    /// `MessageBlock.ID` (9142).
    pub session: Uuid,
    /// `im.fromAgentName`: `Util.FieldToString(MessageBlock.FromAgentName)`
    /// (9132). The fan-out hands it to the recipient at 584 and to the
    /// invitation's body at 625.
    pub from_agent_name: String,
    /// `im.fromGroup`: `MessageBlock.FromGroup` (9140). 327 and 343 assign
    /// `true` whatever the viewer sent, so the fan-out does not read it — but
    /// the message it delivers carries it, and 633 hands it to the invitation.
    pub from_group: bool,
    /// `im.message`: `Utils.BytesToString(MessageBlock.Message)` (9133). The
    /// line itself, delivered unchanged at 584 and carried by the invitation
    /// at 623.
    pub message: String,
    /// `im.offline`: `MessageBlock.Offline != 0` (9143), the pin's handler
    /// reading the byte as the `bool` its constructor takes and that
    /// constructor writing 1 or 0 (`GridInstantMessage.cs` 88-91) — so this is
    /// 0 or 1 and never the viewer's raw byte. Nothing in the fan-out reads
    /// it; 628 does, in the invitation this row builds as `group_chat::invitation`.
    pub offline: u8,
    /// `im.Position`: `MessageBlock.Position` (9144), delivered at 584 and
    /// carried by the invitation at 630.
    pub position: [f32; 3],
    /// `im.binaryBucket`: `MessageBlock.BinaryBucket` (9145). 334 tests it and
    /// 338 fills it from the group's name when it is empty or a lone zero
    /// byte, so the viewer's own bucket wins whenever it carries one.
    pub bucket: Vec<u8>,
}
