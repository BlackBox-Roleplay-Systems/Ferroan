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
// Also cited, under its own notice (MPL-2.0):
//   Tests/InWorldz.Phlox.Tests/InstantMessageCapTests.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.OptionalModules/World/NPC/NPCAvatar.cs
//   Source/OpenSim.Region.OptionalModules/World/NPC/BotManager.cs
//   Source/OpenSim.Framework/Util.cs
//   Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/MessageTransferModule.cs
//   Source/OpenSim.Framework/GridInstantMessage.cs
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/LSL_Api.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   Source/OpenSim.Region.Framework/Interfaces/IMessageTransferModule.cs
//   Source/OpenSim.Region.CoreModules/Avatar/Inventory/Transfer/InventoryTransferModule.cs
//   Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/OfflineMessageModule.cs
//   Tests/InWorldz.Phlox.Tests/InstantMessageCapTests.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The instant-message door (Q369, the P4.F3.5 row): the seam the frame's
//! `llInstantMessage` handler reaches the region's instant-message transfer
//! module through.
//!
//! The crate direction puts the module out of the frame's reach — the region
//! depends on the scene, not the other way round — so the frame owns the trait
//! and the region installs an implementation over its transfer module, the way
//! the remote-data rows install a `RemoteDataDoor` over the XML-RPC module
//! ([`crate::remote_data`]). Q369 left the door uninstalled, so the scene ran
//! the pin's null-module case — `RequestModuleInterface<IMessageTransferModule>()`
//! answering null (`LSLSystemAPI.cs` 1684-1685 at Pin10
//! 7dbaf74dd6d4c520d31875b7e37a31fade29323a) — on every path, which is what
//! the row's recording carries beside its send sections. Q847 (P4.F3.5a)
//! installs one, in `crates/ferroan-region/src/instant_message_door.rs`, over
//! the in-region recipient: [`viewer_message`] is the packet that recipient
//! hears and the region's worker posts it through
//! [`TerrainFrame::send_instant_message`](crate::TerrainFrame::send_instant_message).
//! The pin's two other arms are still not installed — the hypergrid send
//! (`SendGridInstantMessageViaXMLRPC`, 183) and the offline store
//! (`OfflineMessageModule.UndeliveredMessage`) — and P4.30 (Q331) ports the
//! in-memory decision core of `IMessageTransferModule` they run through.
//!
//! The trait carries the message the body builds and none of the module's own
//! types, so the frame never names a region type. The two conversions the body
//! makes before it builds — the message cut and the binary bucket — are here
//! too, beside the bound ids they report, and the handler in `frame.rs` cites
//! the pin's lines.
//!
//! The recording is `fixtures/script-oracle/instant-message.txt`, written by
//! `tools/script-oracle` from a real Phlox engine on the pin with a recording
//! transfer module installed on the scene, and replayed by
//! `crates/ferroan-scene/src/frame/tests/instant_message_replay.rs`.

use std::fmt;
use std::sync::Arc;

use ferroan_diag::{
    Action, Hit, IM_VIEWER_MESSAGE_BYTES, IM_VIEWER_NAME_BYTES, Kind,
    SCRIPT_INSTANT_MESSAGE_BUCKET, SCRIPT_INSTANT_MESSAGE_BYTES, hit,
};
use ferroan_protocol::msgs::ImprovedInstantMessage;
use ferroan_protocol::msgs::improved_instant_message::{AgentData, MessageBlock};
use uuid::Uuid;

/// The bytes `llInstantMessage`'s message may carry: the pin's
/// `MaxInstantMessageBytes` (`LSLSystemAPI.cs` 1713 at Pin10), which
/// `CapInstantMessage` (1723) hands to `CapUtf8Bytes` (1573-1582). The
/// llInstantMessage page the pin's comment cites says a message over 1023 bytes
/// is truncated to 1023 bytes, which holds 1023 ASCII characters or fewer when
/// non-ASCII characters occur.
pub(crate) const MESSAGE_BYTES: usize = 1023;

/// `InstantMessageDialog.MessageFromObject`: the dialog byte the body writes
/// (1696), the object's message. The enum comes from OpenMetaverse, which the
/// pin does not carry in its source, so the number is the plan's and the
/// row's ("Object IM is `MessageFromObject` (dialog 19)", P4.30) and the
/// recording carries the byte the pin's own cast wrote
/// (`fixtures/script-oracle/instant-message.txt`'s `im dialog` line).
pub(crate) const DIALOG_MESSAGE_FROM_OBJECT: u8 = 19;

/// `InstantMessageDialog.MessageFromAgent`: the dialog byte an agent's own
/// message carries (Q636). Two pinned writes name it and agree on the number.
/// `NPCAvatar.InstantMessage` (`NPCAvatar.cs` 202–207 at Pin10
/// `7dbaf74dd6`) passes the literal `0` in the constructor's dialog
/// parameter, and `BotManager.SendInstantMessageForBot` (`BotManager.cs`
/// 1449–1467) passes `(byte)InstantMessageDialog.MessageFromAgent` at 1459.
/// The enum lives in OpenMetaverse, which the pin's source tree does not
/// carry, so the number is read from the package the project builds against
/// instead: `UtopiaSkye.OpenMetaverse` 1.2.9, the `PackageReference` the npc
/// oracle's project file carries and which resolves `InstantMessageDialog`
/// when it compiles the pinned `BotManager.cs`. That build puts
/// `MessageFromAgent` at 0 and `MessageFromObject` at 19, the second agreeing
/// with the byte the script oracle recorded, so the two pin writes are the
/// same dialog and not a divergence between them. The fixture
/// `fixtures/npc/bot-actions.txt` records the byte the pinned file's own cast
/// wrote, which is the witness this constant is checked against.
pub(crate) const DIALOG_MESSAGE_FROM_AGENT: u8 = 0;

/// Phlox `CapInstantMessage` (`LSLSystemAPI.cs` 1723): `CapUtf8Bytes` with
/// [`MESSAGE_BYTES`]. A character the cut would split is dropped whole, so the
/// message stays valid text: the bytes are counted, the cut backs off every
/// continuation byte at its edge, and the text before it is what the body sends.
/// An empty message stays empty and the body sends it — the message field (1695)
/// carries `CapInstantMessage(message)` with no check of its own.
///
/// The cut reports a truncate on `script.instant-message-bytes` with the
/// message's own byte count, as the object-say cut reports `script.chat-bytes`;
/// the pin cuts silently.
///
/// Q636's bot instant-message door runs the same cut under the same route:
/// `BotManager.SendInstantMessageForBot` (`BotManager.cs` 1449–1467 at Pin10)
/// hands `InstantMessageModule.OnInstantMessage` (141–190) the message it was
/// given and the pinned module bounds nothing, so the only cut either path
/// runs is this one, and a readout that named two routes for one bound would
/// say less than this one does.
pub(crate) fn cap_message(message: &str) -> &str {
    let bytes = message.as_bytes();
    if bytes.len() <= MESSAGE_BYTES {
        return message;
    }
    let mut cut = MESSAGE_BYTES;
    while cut > 0 && (bytes[cut] & 0xC0) == 0x80 {
        cut -= 1;
    }
    let observed = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    let configured = u64::try_from(MESSAGE_BYTES).unwrap_or(u64::MAX);
    hit(&Hit {
        id: SCRIPT_INSTANT_MESSAGE_BYTES,
        kind: Kind::Hard,
        configured,
        observed,
        action: Action::Truncate,
        route: "instant-message",
        agent_id: None,
    });
    &message[..cut]
}

/// The body's binary bucket (1706-1707): `Util.StringToBytes256` of
/// `"{RegionName}/{(int)X}/{(int)Y}/{(int)Z}"` — the region's name and the part's
/// absolute position, each coordinate truncated toward zero as C#'s `(int)`
/// casts do. `StringToBytes256` (`Util.cs` 2880-2883 at Pin10) is
/// `Utils.StringToBytes(str, 255)`, which lives in OpenMetaverse; the crate's
/// port of that same conversion is the create-update text field
/// ([`crate::create_update::text_field_with`], which cites
/// `UtilsConversions.cs` 1990-2001): the UTF-8 bytes cut on a character
/// boundary at 254, a U+0000 ending the text before it is encoded, one NUL
/// appended, and nothing written for an empty field — the 255 counted with the
/// terminator inside it. The port's cap edge and NUL rule are checked against
/// the pinned conversion's own returned bytes, not against the port's
/// arithmetic: `tools/object-say-oracle` calls `Util.StringToBytes256` at the
/// pins and records what it returned in
/// `fixtures/object-say/bucket-long.bin` and `bucket-nul.bin`, and the test
/// below compares them. The conversion reports a truncate on
/// `script.instant-message-bucket`, this call's own bound id; the pin's is
/// silent.
///
/// What a viewer shows is the pin's own comment's: the bucket carries the
/// object's location as `Region/x/y/z`, which viewers show as a link, kept for a
/// recipient who is offline (1698-1701).
pub(crate) fn bucket(region_name: &str, position: [f32; 3]) -> Vec<u8> {
    let text = format!(
        "{}/{}/{}/{}",
        region_name, position[0] as i32, position[1] as i32, position[2] as i32,
    );
    crate::create_update::text_field_with(&text, SCRIPT_INSTANT_MESSAGE_BUCKET, "instant-message")
}

/// Why a door call did not run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoorError {
    /// A bound the module refused and reported under its own limit id. Ferroan's
    /// bound and not the pin's — `MessageTransferModule.SendInstantMessage`
    /// (`MessageTransferModule.cs` 140 at Pin10) bounds nothing — so the handler
    /// answers the refusal and the script stops, the frame's established shape
    /// for a bound. Nothing the body builds reaches one: the message is cut to
    /// [`MESSAGE_BYTES`] before the door runs and the bucket is at most
    /// the 255 bytes `Util.StringToBytes256` writes for the bucket.
    Bound,
}

impl fmt::Display for DoorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bound => write!(
                f,
                "the transfer module refused the message on one of its bounds"
            ),
        }
    }
}

/// One grid instant message: the fields the pin's body sets, field for field
/// (`LSLSystemAPI.cs` 1688-1708), and the shape the region's transfer module
/// takes (`GridInstantMessage.cs` 35-48 at Pin10, ported in
/// `crates/ferroan-region/src/instant_message.rs`). The door carries it so the
/// frame never names a region type; the identifiers are UUIDs here and `Guid`
/// values on the wire, as they are there.
#[derive(Clone, Debug, PartialEq)]
pub struct OutboundMessage {
    /// `fromAgentID = m_host.OwnerID.Guid` (1690): the part's owner, not the
    /// part's creator and not the script's item.
    pub from_agent_id: Uuid,
    /// `fromAgentName = m_host.Name` (1694): the part's name.
    pub from_agent_name: String,
    /// `toAgentID = targetID.Guid` (1691): the key the call named, parsed.
    pub to_agent_id: Uuid,
    /// `dialog = (byte)InstantMessageDialog.MessageFromObject` (1696): 19, the
    /// object's message. The enum comes from OpenMetaverse, which the pin does
    /// not carry in its source; the recording carries the byte the pin's cast
    /// wrote, and YEngine writes the literal 19 with the comment
    /// `// MessageFromObject` (`LSL_Api.cs` 4338), the two agreeing.
    pub dialog: u8,
    /// `fromGroup = false` (1697).
    pub from_group: bool,
    /// `message = CapInstantMessage(message)` (1695): the cut text, empty
    /// included.
    pub message: String,
    /// `imSessionID = m_host.UUID.Guid` (1692): the part's own UUID, the session
    /// an offline recipient's reply would name.
    pub im_session_id: Uuid,
    /// `offline = 1` (1702): kept for a recipient who is offline, the pin's
    /// comment (1698-1701) citing Halcyon and YEngine and the SL wiki's
    /// offline-to-email rule. YEngine sends 0 (`LSL_Api.cs` 4340), which the
    /// plan records and is not the pass rule.
    pub offline: u8,
    /// `Position = m_host.AbsolutePosition` (1704): the part's world position,
    /// which the bucket's text and the viewer's link both read.
    pub position: [f32; 3],
    /// `binaryBucket = Util.StringToBytes256(...)` (1706-1707): see [`bucket`].
    pub binary_bucket: Vec<u8>,
    /// `ParentEstateID = World.RegionInfo.EstateSettings.ParentEstateID`
    /// (1703): the estate's parent, the value a stock region carries as 1.
    /// YEngine reads `EstateSettings.EstateID` (`LSL_Api.cs` 4341), which the
    /// plan records and is not the pass rule.
    pub parent_estate_id: u32,
    /// `RegionID = World.RegionInfo.RegionID.Guid` (1705).
    pub region_id: Uuid,
    /// `timestamp = (uint)Util.UnixTimeSinceEpoch()` (1693): the C# `int`
    /// truncation of the seconds since the epoch, cast to the wire's `uint`.
    pub timestamp: u32,
}

/// `LLClientView.SendInstantMessage(im)` (`LLClientView.cs` 1167-1256 at Pin10
/// 7dbaf74dd6d4c520d31875b7e37a31fade29323a): the packet a recipient **holding
/// a presence in this region** hears, as the `ImprovedInstantMessage` the
/// circuit encodes.
///
/// The pin hand-builds the datagram rather than running the template's encoder,
/// and the reason is the coding flag: its header (1160-1165) is
/// `MSG_RELIABLE` with `MSG_ZEROCODED` commented out — "not doing spec
/// zeroencode on this" — and `ferroan-client`'s `im_payload` reaches the same
/// bytes by encoding the message and forcing `Coding::Plain`. The header's
/// comment names "ID 139 (low frequency bigendian)" and its last byte is 254;
/// the byte is the one that governs, and the template's
/// `ImprovedInstantMessage Low 254 NotTrusted Zerocoded` agrees with it.
///
/// Three fields are not the message's own. `AgentData.SessionID` is
/// `UUID.Zero` whatever the session id is (1183, under the pin's own
/// `// sessionID zero?? TO check`). `MessageBlock.ID` is the session id the
/// body set, or the sender XORed with the recipient when that session id is
/// nil (1196-1200, the pin's `// this is odd`); a part's UUID is never nil, so
/// that branch is here for the shape of the pin and not for a caller, and
/// [`xor_uuid`] is its per-byte form. Nothing else in the workspace drives it,
/// so `a_nil_session_id_writes_the_sender_xored_with_the_recipient` below covers
/// it against a hand-written vector. The four trailing bytes are the unused
/// `EstateBlock`, which the pin writes as zeros at 1248-1251 with its own
/// `// EstateBlock does not seem in use TODO`.
///
/// The name and the message go through the same `Util.osUTF8Getbytes` cut the
/// give's offer packet uses
/// ([`crate::inventory_transfer::text_field_with_route`]) and report under the
/// same two ids, `im.viewer-name-bytes` and `im.viewer-message-bytes`, on this
/// route. The message cannot reach its cut: [`cap_message`] already left it at
/// [`MESSAGE_BYTES`] or fewer, and 1211 leaves room for 1024 — one byte more
/// than the script's own cap at `LSLSystemAPI.cs` 1713. The name is the part's
/// own, which nothing bounds, so it can.
///
/// The bucket is copied, not re-encoded: [`bucket`] already ran
/// `Util.StringToBytes256` over it and 1240-1242 writes those bytes under a
/// two-byte length, which the template's `Variable 2` does itself.
pub fn viewer_message(message: &OutboundMessage) -> ImprovedInstantMessage {
    let id = if message.im_session_id == Uuid::nil() {
        xor_uuid(message.from_agent_id, message.to_agent_id)
    } else {
        message.im_session_id
    };
    ImprovedInstantMessage {
        agent_data: AgentData {
            agent_id: message.from_agent_id,
            // 1183: `UUID.Zero.ToBytes(data, 26)`, the session id of the agent
            // block is always zero on this packet.
            session_id: Uuid::nil(),
        },
        message_block: MessageBlock {
            from_group: message.from_group,
            to_agent_id: message.to_agent_id,
            parent_estate_id: message.parent_estate_id,
            region_id: message.region_id,
            position: glam::Vec3::from(message.position),
            offline: message.offline,
            dialog: message.dialog,
            id,
            timestamp: message.timestamp,
            from_agent_name: crate::inventory_transfer::text_field_with_route(
                &message.from_agent_name,
                crate::inventory_transfer::NAME_MAX,
                IM_VIEWER_NAME_BYTES,
                "instant-message",
            ),
            message: crate::inventory_transfer::text_field_with_route(
                &message.message,
                crate::inventory_transfer::MESSAGE_MAX,
                IM_VIEWER_MESSAGE_BYTES,
                "instant-message",
            ),
            binary_bucket: message.binary_bucket.clone(),
        },
        estate_block: Default::default(),
        omitted_trailing_blocks: 0,
    }
}

/// `fromAgentID ^ toAgentID` (1198): C#'s `Guid` operator XORs the two
/// 16-byte arrays element for element, and `uuid`'s `Uuid` implements no
/// bitwise operator, so the bytes are paired by hand. `as_bytes` and .NET's
/// `ToByteArray` agree on the order, which is the order `UUID.ToBytes` writes.
fn xor_uuid(left: Uuid, right: Uuid) -> Uuid {
    let (left, right) = (left.as_bytes(), right.as_bytes());
    Uuid::from_bytes(core::array::from_fn(|index| left[index] ^ right[index]))
}

/// The door the frame's `llInstantMessage` handler runs through (Q369).
///
/// The implementation runs on the frame thread: the scene-call handler runs
/// inside the frame's request loop while the calling script thread waits. It
/// must not block on the script thread, and the pin's body gives it nothing to
/// wait for — the send is `tr.SendInstantMessage(msg, success => {})` (1710),
/// whose callback the body leaves empty, so the answer carries nothing back.
pub trait InstantMessageDoor: Send + Sync {
    /// `IMessageTransferModule.SendInstantMessage(im, result => {})`
    /// (`IMessageTransferModule.cs` 49 at Pin10), with the body's empty
    /// callback. `MessageTransferModule`'s own implementation (140-184) tries a
    /// root presence in every scene the module knows and answers `result(true)`
    /// on the first one, then a remembered child agent unless `ToRootOnly` is
    /// set, then the hypergrid send (`SendGridInstantMessageViaXMLRPC`, 183,
    /// whose async path raises `HandleUndeliverableMessage` — 540, 547 — and so
    /// signals `OnUndeliveredMessage`, 186-188); the body passes no `ToRootOnly`,
    /// so the default false stands.
    fn send(&self, message: &OutboundMessage) -> Result<(), DoorError>;
}

/// The seat the pin's callback answers through (Q666). The give's off-region arm
/// hands the stored copy's message to the same region transfer module
/// [`InstantMessageDoor`] reaches, and the only thing the frame does with the
/// answer is decide whether the giver is alerted at
/// `InventoryTransferModule.cs` 265-269.
///
/// The pin's send is `void SendInstantMessage(GridInstantMessage im,
/// MessageResultNotification result, bool ToRootOnly = false)`
/// (`IMessageTransferModule.cs` 49 at Pin10) over
/// `delegate void MessageResultNotification(bool success)` (32): it returns
/// nothing and the answer arrives through `result`, later, and for the grid send
/// on another thread — `MessageTransferModule.cs` 183 hands the message to
/// `IMXMLRPCSendWorkers` (455-464) and the callback then runs inside
/// `HandleUndeliverableMessage` on that worker (540, 547, 595, 600). So a door
/// answers through this seat and not through its own return: the frame's request
/// channel is unbounded, so the seat posts the answer and never blocks the door,
/// and the frame raises the alert on its own thread instead of being stalled by
/// the wire.
///
/// `success` is the pin's own `bool`, and the remarks at `IMessageTransferModule.cs`
/// 43-45 are what makes `false` the normal undeliverable answer for an inventory
/// offer: the callback is called with `false` whenever delivery fails, unless the
/// dialog is `MessageFromAgent` (0), and `InventoryOffered` is dialog 4
/// (`fixtures/give/cases.json` `enums.dialog`). An `OnUndeliveredMessage` handler
/// does not replace that call — `HandleUndeliverableMessage` raises the event and
/// *then* calls the callback (`MessageTransferModule.cs` 193-199), `result(true)`
/// only for `MessageFromAgent` and `result(false)` for every other dialog — so
/// whether a region has offline messages installed cannot change the answer an
/// inventory offer gets, and the giver is alerted at 268 either way
/// (`OfflineMessageModule.cs` 114 subscribes the handler and 227-232 stores the
/// offer and returns). The one path that skips the callback is a zero
/// `toAgentID`, which returns before it calls back (143-144); a door that takes
/// it never calls this seat, and the giver hears nothing.
#[derive(Clone)]
pub struct OffRegionResult {
    answer: Arc<dyn Fn(bool) + Send + Sync>,
}

impl OffRegionResult {
    /// The frame builds one per hand-off, over its own request channel.
    pub(crate) fn new(answer: impl Fn(bool) + Send + Sync + 'static) -> Self {
        Self {
            answer: Arc::new(answer),
        }
    }

    /// `result(success)`, as the module calls it. The frame answers every call on
    /// its own, so a door that called twice would raise the alert twice — which
    /// is what the pin's callback does for a module that called it twice.
    pub fn call(&self, success: bool) {
        (self.answer)(success);
    }
}

/// The hand-off the give's off-region arm makes
/// (`InventoryTransferModule.cs` 260-271 at Pin10, Q666).
///
/// It reaches the same region transfer module [`InstantMessageDoor`] does. It
/// is a second door and not a second method on that one because the two call
/// sites read different things out of the pin's single callback: Q369's
/// `llInstantMessage` body passes an empty callback (`LSLSystemAPI.cs` 1710)
/// and so has no answer to carry, while this arm's callback is the giver's
/// alert. [`OutboundMessage`] is shared and is field for field the region's
/// `GridInstantMessage`, so the region implements both over one
/// `MessageTransfer` and adds no second sender.
///
/// Like [`InstantMessageDoor::send`], the implementation runs on the frame
/// thread and must not block, and the answer does not come back from it. The
/// pin's `SendInstantMessage` is fire-and-forget and its callback arrives later
/// from the XML-RPC worker (`MessageTransferModule.cs` 183, 455-464, 540, 547,
/// 595, 600), so a door that waited for the wire would stall the frame for
/// something the pin does not wait for, and a door that answered synchronously
/// could not report the pin's failure at all. The answer goes through
/// [`OffRegionResult`], from whatever thread the pin's own callback would run on.
pub trait OffRegionSendDoor: Send + Sync {
    /// `IMessageTransferModule.SendInstantMessage(im, result => ...)`
    /// (`IMessageTransferModule.cs` 49 at Pin10) with the callback at 265-269.
    /// The `Result` is the send itself running or not, and nothing about the
    /// delivery: `Err` is [`DoorError::Bound`], a Ferroan cap the module refused,
    /// which the pin's module has no path for and which runs no callback.
    /// `Ok(())` means the module took the message, and the answer to it arrives
    /// later through `result` — or never arrives, which is the pin's zero
    /// `toAgentID` return at `MessageTransferModule.cs` 143-144.
    fn send(&self, message: &OutboundMessage, result: OffRegionResult) -> Result<(), DoorError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cut is the pin's: a message at the cap is whole, one byte over is
    /// cut to the cap, and a multibyte character the cut would split is dropped
    /// whole rather than replaced. The five cases are the pin's own cap tests'
    /// (`Tests/InWorldz.Phlox.Tests/InstantMessageCapTests.cs` 47-90 at Pin10 —
    /// read for its cases and its code is not copied) and the empty message the
    /// body sends beside them; the three the recording carries as sections are
    /// the first, second and third of those five.
    #[test]
    fn the_message_cut_is_the_pins() {
        // The lock, as the give queue's bound tests take it: `ferroan_limit_hits_total`
        // is process-global and cargo runs one binary's tests in parallel, and the
        // two tests below raise these same ids.
        let _limits = crate::parcels::limits_lock();
        let exact = "a".repeat(MESSAGE_BYTES);
        assert_eq!(
            cap_message(&exact),
            exact.as_str(),
            "1023 bytes is the cap, not over it"
        );

        let over = "a".repeat(MESSAGE_BYTES + 1);
        let cut = cap_message(&over);
        assert_eq!(cut.len(), MESSAGE_BYTES, "1024 bytes is cut to 1023");
        assert_eq!(cut, "a".repeat(MESSAGE_BYTES));

        // 1022 one-byte characters and one two-byte character: 1024 bytes in
        // 1023 characters. Cutting at 1023 bytes would split the last
        // character, which the cap drops whole.
        let split = format!("{}{}", "a".repeat(1022), '\u{e9}');
        assert_eq!(split.len(), 1024, "the case is 1024 bytes");
        assert_eq!(split.chars().count(), 1023, "and 1023 characters");
        assert_eq!(
            cap_message(&split),
            "a".repeat(1022).as_str(),
            "the split character is dropped"
        );

        // 511 two-byte characters and one one-byte character: exactly the cap.
        let fits = format!("{}a", "\u{e9}".repeat(511));
        assert_eq!(
            fits.len(),
            MESSAGE_BYTES,
            "the fitting case is the cap itself"
        );
        assert_eq!(cap_message(&fits), fits.as_str());

        // 600 two-byte characters, 1200 bytes: 511 whole characters fit and the
        // 512th would need 1024, so the cut lands below the cap at 1022 — the
        // pin's far-over case (InstantMessageCapTests.cs 83-90).
        let far = "\u{e9}".repeat(600);
        let far_fits = "\u{e9}".repeat(511);
        assert_eq!(far.len(), 1200, "the far-over case is 1200 bytes");
        assert_eq!(far_fits.len(), 1022, "and 511 of them are 1022 bytes");
        assert_eq!(
            cap_message(&far),
            far_fits.as_str(),
            "the 512th character is dropped whole, past the cap"
        );

        // An empty message stays empty, and the body sends it (1695 carries
        // `CapInstantMessage(message)` with no check of its own).
        assert_eq!(cap_message(""), "");
    }

    /// The bucket is `Util.StringToBytes256` of the body's text: the name and
    /// the three coordinates truncated toward zero, one NUL ending it. The cap
    /// edge and the NUL rule are the pinned conversion's own returned bytes,
    /// recorded by `tools/object-say-oracle`'s call of `Util.StringToBytes256`
    /// in `fixtures/object-say/bucket-long.bin` and `bucket-nul.bin`.
    #[test]
    fn the_bucket_is_the_pins_text_and_terminator() {
        let _limits = crate::parcels::limits_lock();
        assert_eq!(
            bucket("Region", [12.5, 40.0, 23.5]),
            "Region/12/40/23\0".as_bytes(),
            "the casts truncate toward zero, as C#'s (int) does"
        );
        assert_eq!(
            bucket("Region", [-3.75, -0.5, 0.0]),
            "Region/-3/0/0\0".as_bytes(),
            "a negative coordinate truncates toward zero and not down"
        );
        // The cap edge: the oracle called the pin's own `StringToBytes256` with
        // the text `bucket` builds for a 300-byte region name and the position
        // (1, 2, 3), and the fixture is the bytes the conversion returned — 254
        // of text and the NUL, the cap counted with the terminator inside it.
        let long_fixture: &[u8] = include_bytes!("../../../fixtures/object-say/bucket-long.bin");
        let long = bucket(&"R".repeat(300), [1.0, 2.0, 3.0]);
        assert_eq!(
            long, long_fixture,
            "the cap edge is the pinned conversion's, not the port's arithmetic"
        );
        // The NUL rule: the oracle called it with a U+0000 inside the text,
        // which ends the text before it is encoded.
        let nul_fixture: &[u8] = include_bytes!("../../../fixtures/object-say/bucket-nul.bin");
        let nul = bucket("R\0egion", [1.0, 2.0, 3.0]);
        assert_eq!(
            nul, nul_fixture,
            "a U+0000 ends the text before it is encoded"
        );
        // The fixture is the oracle's own run at the pins REFERENCES.md names.
        let text = include_str!("../../../fixtures/object-say/bucket.txt");
        let digest = include_str!("../../../fixtures/object-say/bucket.sha256");
        assert_eq!(
            sha256_bucket(text, &[long_fixture, nul_fixture]),
            digest.trim(),
            "the fixture files are the ones the oracle recorded"
        );
    }

    fn sha256_bucket(text: &str, files: &[&[u8]]) -> String {
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(text.as_bytes());
        for file in files {
            hasher.update(file);
        }
        hasher
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    /// Both cuts report, each on its own id: a message at the cap is not a hit,
    /// a message over it is, and a bucket whose text reaches the conversion's
    /// cap reports the bucket's id and not the message's.
    #[test]
    fn the_two_cuts_report_their_own_bounds() {
        let _limits = crate::parcels::limits_lock();
        let message_before = crate::parcels::limit_hits(SCRIPT_INSTANT_MESSAGE_BYTES, "truncate");
        let bucket_before = crate::parcels::limit_hits(SCRIPT_INSTANT_MESSAGE_BUCKET, "truncate");

        assert_eq!(cap_message(&"a".repeat(MESSAGE_BYTES)).len(), MESSAGE_BYTES);
        assert_eq!(
            crate::parcels::limit_hits(SCRIPT_INSTANT_MESSAGE_BYTES, "truncate"),
            message_before,
            "a message at the cap is not a hit"
        );

        let _ = cap_message(&"a".repeat(MESSAGE_BYTES + 5));
        assert_eq!(
            crate::parcels::limit_hits(SCRIPT_INSTANT_MESSAGE_BYTES, "truncate"),
            message_before + 1,
            "a message over the cap reports one truncate"
        );
        assert_eq!(
            crate::parcels::limit_hits(SCRIPT_INSTANT_MESSAGE_BUCKET, "truncate"),
            bucket_before,
            "and the message's cut does not raise the bucket's id"
        );

        let _ = bucket(&"R".repeat(300), [1.0, 2.0, 3.0]);
        assert_eq!(
            crate::parcels::limit_hits(SCRIPT_INSTANT_MESSAGE_BUCKET, "truncate"),
            bucket_before + 1,
            "a bucket whose text reaches the cap reports the bucket's bound"
        );
    }

    /// A message of the fields `llInstantMessage`'s own fields carry, with the
    /// three ids a test asks for. Everything else is a value the body sets, so a
    /// packet built here differs from the capture test's in `ferroan-client`
    /// only in its session id.
    fn outbound(from: Uuid, to: Uuid, session: Uuid) -> OutboundMessage {
        OutboundMessage {
            from_agent_id: from,
            from_agent_name: "Sender".to_owned(),
            to_agent_id: to,
            dialog: DIALOG_MESSAGE_FROM_OBJECT,
            from_group: false,
            message: "hello".to_owned(),
            im_session_id: session,
            offline: 1,
            position: [1.0, 2.0, 3.0],
            binary_bucket: bucket("Region", [1.0, 2.0, 3.0]),
            parent_estate_id: 1,
            region_id: Uuid::from_u128(7),
            timestamp: 1_700_000_000,
        }
    }

    /// The pin's odd branch: a nil session id writes the sender XORed with the
    /// recipient (`LLClientView.cs` 1196-1200, under the pin's own
    /// `// this is odd`). No script caller reaches it — `llInstantMessage` sets
    /// the part's own UUID (`LSLSystemAPI.cs` 1692), which is never nil — so the
    /// replay and the capture test cannot cover it either, and a mutation in
    /// [`xor_uuid`] would survive every other test in the workspace.
    ///
    /// The expected bytes are written out by hand from the two inputs and checked
    /// against them before they are used, so what the assertion below tests is
    /// `viewer_message` and not [`xor_uuid`], which would only prove the port
    /// calls itself. The second half drives the other arm, so a test that passed
    /// on an inverted branch would fail here.
    #[test]
    fn a_nil_session_id_writes_the_sender_xored_with_the_recipient() {
        let from = [
            0x0f, 0x1e, 0x2d, 0x3c, 0x4b, 0x5a, 0x69, 0x78, 0x87, 0x96, 0xa5, 0xb4, 0xc3, 0xd2,
            0xe1, 0xf0,
        ];
        let to = [
            0xff, 0x00, 0xff, 0x00, 0x0f, 0xf0, 0x0f, 0xf0, 0xaa, 0x55, 0xaa, 0x55, 0x12, 0x34,
            0x12, 0x34,
        ];
        let xored = [
            0xf0, 0x1e, 0xd2, 0x3c, 0x44, 0xaa, 0x66, 0x88, 0x2d, 0xc3, 0x0f, 0xe1, 0xd1, 0xe6,
            0xf3, 0xc4,
        ];
        for (index, expected) in xored.iter().enumerate() {
            assert_eq!(from[index] ^ to[index], *expected, "the hand-written XOR");
        }

        let packet = viewer_message(&outbound(
            Uuid::from_bytes(from),
            Uuid::from_bytes(to),
            Uuid::nil(),
        ));
        assert_eq!(
            packet.message_block.id.as_bytes(),
            &xored,
            "a nil session id writes `fromAgentID ^ toAgentID` (1198)"
        );
        assert_eq!(
            packet.agent_data.session_id,
            Uuid::nil(),
            "and the agent block's session id is zero whatever it was (1183)"
        );

        let session = Uuid::from_bytes([
            0x87, 0x06, 0x05, 0x04, 0x03, 0x02, 0x01, 0x00, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05,
            0x06, 0x07,
        ]);
        let packet = viewer_message(&outbound(
            Uuid::from_bytes(from),
            Uuid::from_bytes(to),
            session,
        ));
        assert_eq!(
            packet.message_block.id, session,
            "a session id the body set is written back (1200)"
        );
    }
}
