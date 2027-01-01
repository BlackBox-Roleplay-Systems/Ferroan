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
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs,
//   Source/OpenSim.Region.OptionalModules/World/NPC/BotManager.cs.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/InstantMessageModule.cs
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.OptionalModules/World/NPC/BotManager.cs
//   Source/OpenSim.Framework/GridInstantMessage.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The five `InstantMessageDialog` values a viewer's private message rides, and
//! the one packet the circuit posts for them (Q943, P6.52 taken into Phase 5 as
//! P5.119).
//!
//! A private message is not a separate packet. The viewer packs it as
//! `ImprovedInstantMessage` exactly as it packs an inventory offer or a group
//! chat session line, and `HandlerImprovedInstantMessage` (`LLClientView.cs`
//! 9126-9149 at Pin10 `7dbaf74dd6`) reads it off the same `MessageBlock` and
//! raises the same `OnInstantMessage`. What differs is the dialog byte, and the
//! module that subscribes: `InstantMessageModule` (`Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/InstantMessageModule.cs`)
//! for these five, `InventoryTransferModule` for the offer and its four answers
//! and `GroupsMessagingModule` for the session's four.
//!
//! The id is 254 on the low channel, and 254 is what the wire carries:
//! `LLClientView.cs` 1160-1165 writes `ff ff 00 fe` after the flags and the
//! sequence, the comment on that line names the id 139 and the bytes beside it
//! do not, and every one of the thirteen datagrams
//! `fixtures/private-message/receipts.json` recorded whole at Pin10 decodes to
//! `header.id` 254.
//!
//! The values are `InstantMessageDialog`, an OpenMetaverse enumeration the pin's
//! own tree does not carry as source, so they are taken from the deployed
//! assembly rather than read off a name: the oracle's `csproj` references
//! `UtopiaSkye.OpenMetaverse` 1.2.9, the version the pin's
//! `Directory.Build.props` names, and casts its enum members to write the
//! recording; [`crate::group_chat`]'s four come from the same assembly. The
//! region's replay test then holds these five constants to the numbers it
//! recorded — a dialog Ferroan does not admit takes no place, so a case that
//! expects a delivery fails on what arrived. The pin's own writes agree where
//! the source names one — `LSLSystemAPI.cs` 1696 for `MessageFromObject`,
//! `BotManager.cs` 1459 for `MessageFromAgent` — and
//! `fixtures/npc/bot-actions.txt` names `StartTyping` and `StopTyping` by the
//! enum member and not by a number.
//!
//! | value | `InstantMessageDialog` | what a viewer sends it for |
//! | --- | --- | --- |
//! | 0 | `MessageFromAgent` | an instant message |
//! | 19 | `MessageFromObject` | object mail, and the object's own name in `FromAgentName` |
//! | 20 | `BusyAutoResponse` | the pin's own "not logged in" answer, echoed back |
//! | 41 | `StartTyping` | the recipient's typing indicator on |
//! | 42 | `StopTyping` | the recipient's typing indicator off |
//!
//! [`is_private_dialog`] is the module's `switch` (146-156) and
//! [`is_answered_dialog`] is its callback's second `switch` (171-179): a message
//! that cannot be delivered is answered for 0 and 20 and is silent for 19, 41
//! and 42.

use uuid::Uuid;

/// `InstantMessageDialog.MessageFromAgent` (0): an instant message between two
/// avatars. `ferroan_scene::instant_message::DIALOG_MESSAGE_FROM_AGENT` holds the
/// same value for the script door (Q847), which carries that constant's own
/// provenance; this is the viewer's copy of it and the two are one number.
pub const DIALOG_MESSAGE_FROM_AGENT: u8 = 0;
/// `InstantMessageDialog.MessageFromObject` (19): object mail.
/// `ferroan_scene::instant_message::DIALOG_MESSAGE_FROM_OBJECT` holds the same
/// value for the object path, off `LSLSystemAPI.cs` 1696.
pub const DIALOG_MESSAGE_FROM_OBJECT: u8 = 19;
/// `InstantMessageDialog.BusyAutoResponse` (20). The pin raises it only as its
/// own answer to a message it could not deliver
/// (`InstantMessageModule.cs` 181-187), but a viewer may send one and the
/// module admits it, so it is read here like any other.
pub const DIALOG_BUSY_AUTO_RESPONSE: u8 = 20;
/// `InstantMessageDialog.StartTyping` (41).
pub const DIALOG_START_TYPING: u8 = 41;
/// `InstantMessageDialog.StopTyping` (42).
pub const DIALOG_STOP_TYPING: u8 = 42;

/// True for one of the five dialogs `InstantMessageModule.OnInstantMessage`
/// admits (146-156). A dialog outside the five returns before the offline byte
/// is cleared and before the transfer module is called, so the circuit posts
/// nothing for it and the viewer is given nothing.
///
/// The group chat session's four (13, 15, 17 and 18) and the inventory
/// module's five (4, 5, 6, 10 and 11) are not here: each has its own arm in the
/// circuit's dialog switch and its own module in the region.
pub fn is_private_dialog(dialog: u8) -> bool {
    matches!(
        dialog,
        DIALOG_MESSAGE_FROM_AGENT
            | DIALOG_MESSAGE_FROM_OBJECT
            | DIALOG_BUSY_AUTO_RESPONSE
            | DIALOG_START_TYPING
            | DIALOG_STOP_TYPING
    )
}

/// True for the two dialogs the pin answers when the transfer module reports a
/// failure: `MessageFromAgent` and `BusyAutoResponse`
/// (`InstantMessageModule.cs` 171-187, whose first `switch` returns without an
/// answer for `StartTyping`, `StopTyping` and `MessageFromObject` at 173-176).
///
/// The answer is a `BusyAutoResponse` carrying
/// [`UNDELIVERED_TEXT`], and it reaches the sender and not the recipient.
pub fn is_answered_dialog(dialog: u8) -> bool {
    matches!(
        dialog,
        DIALOG_MESSAGE_FROM_AGENT | DIALOG_BUSY_AUTO_RESPONSE
    )
}

/// `im.fromAgentName` of the pin's failure reply: the literal `"System"` at
/// `InstantMessageModule.cs` 182.
pub const SYSTEM_NAME: &str = "System";

/// `im.message` of the pin's failure reply, verbatim from
/// `InstantMessageModule.cs` 185. This is the instant-message module's string
/// and not the offline module's `User is not logged in. Message saved.`
/// (P6.29, Q869), which is a different row and a different text.
pub const UNDELIVERED_TEXT: &str = "Unable to send instant message. User is not logged in.";

/// One inbound private message, as `HandlerImprovedInstantMessage`
/// (`LLClientView.cs` 9126-9149 at Pin10 `7dbaf74dd6`) builds the
/// `GridInstantMessage` from.
///
/// The shape is [`super::group_chat::Packet`]'s and the ten fields are read off
/// the same block by the same switch, each cited to the line that reads it. The
/// three the pin's own scene constructor stamps are not here, for the reason
/// `group_chat::Packet` gives: the circuit holds the viewer's packet and not the
/// region's `RegionInfo`, so `ParentEstateID` and `RegionID`
/// (`GridInstantMessage.cs` 95-99) and the `timestamp` the handler's `addTimestamp`
/// asks for (9146) are the region's to read.
///
/// `MessageBlock` carries no agent id of its own, so there is no field a sender
/// can put where the validated one belongs: [`Self::from_agent`] is the id the
/// circuit's own `NeedValidateIDs` check already matched against this connection.
#[derive(Clone, Debug, PartialEq)]
pub struct Packet {
    /// The dialog byte, one of the five [`is_private_dialog`] admits.
    pub dialog: u8,
    /// `im.fromAgentID`: the avatar that sent it. Built from
    /// `AgentData.AgentID` (9136), the id `valid_packet_ids` matched against this
    /// circuit, and never from a field a sender could put in the block.
    pub from_agent: Uuid,
    /// `im.toAgentID` (9138): the avatar the sender addressed. A nil id is the
    /// pin's "nobody" and `MessageTransferModule.SendInstantMessage` 143-144
    /// returns before any callback, so no delivery and no answer follow it.
    pub to_agent: Uuid,
    /// `im.imSessionID`: `MessageBlock.ID` (9142), the session the viewer names.
    /// A nil id is written on the wire as the sender xored with the recipient
    /// (`LLClientView.cs` 1196-1200).
    pub session: Uuid,
    /// `im.fromAgentName`: `Util.FieldToString(MessageBlock.FromAgentName)`
    /// (9132). The pin sends this claimed name to the recipient unmodified:
    /// `OnViewerInstantMessage`, which would replace it with the client's own
    /// first and last name, is commented out at 134-140.
    pub from_agent_name: String,
    /// `im.fromGroup`: `MessageBlock.FromGroup` (9140).
    pub from_group: bool,
    /// `im.message`: `Utils.BytesToString(MessageBlock.Message)` (9133).
    pub message: String,
    /// `im.offline`: `MessageBlock.Offline != 0` (9143), read the way the pin's
    /// handler reads it, so this is 0 or 1 and never the viewer's raw byte.
    /// `OnInstantMessage` clears it to 0 at 158-159 for a non-null client, which
    /// every viewer packet is, so what reaches the recipient is always 0.
    pub offline: u8,
    /// `im.Position`: `MessageBlock.Position` (9144).
    pub position: [f32; 3],
    /// `im.binaryBucket`: `MessageBlock.BinaryBucket` (9145).
    pub bucket: Vec<u8>,
}
