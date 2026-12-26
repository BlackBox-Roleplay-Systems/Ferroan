// Copyright (c) 2026 Ferroan contributors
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
//! inventory-transfer dialogs already ride, and the dialog switch at
//! `circuit.rs` 3902-3905 is where they are read.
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
/// (4, 5, 6, 10 and 11, across the two arms at `circuit.rs` 3905-3925 and
/// 3926-3958). A dialog outside the nine posts nothing, as the pin's
/// `switch` falls through for them.
pub fn is_session_dialog(dialog: u8) -> bool {
    matches!(
        dialog,
        DIALOG_SESSION_ADD | DIALOG_SESSION_GROUP_START | DIALOG_SESSION_SEND | DIALOG_SESSION_DROP
    )
}

/// One inbound chat-session packet: the four fields the module reads off a
/// `GridInstantMessage` before it decides anything.
///
/// The line's own text, the sender's name and the grid fields (`fromGroup`,
/// `RegionID`, the estate, the timestamp, the bucket) are not here, because
/// this row reads none of them. P5.23g's `SendMessageToGroup` (289-427) reads
/// the text, the name and the bucket, and P5.23h's `OnGridInstantMessage`
/// (454-548) reads `fromGroup` and `RegionID`; each widens this packet with the
/// fields it gates on rather than carrying fields this row never reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packet {
    /// The dialog byte, one of the four [`is_session_dialog`] admits.
    pub dialog: u8,
    /// `im.fromAgentID`: the avatar the viewer says sent it.
    pub from_agent: Uuid,
    /// `im.toAgentID`: for a session packet the session id itself, not an
    /// avatar — the viewer addresses the group.
    pub to_agent: Uuid,
    /// `im.imSessionID`: the group whose chat session this is.
    pub session: Uuid,
}
