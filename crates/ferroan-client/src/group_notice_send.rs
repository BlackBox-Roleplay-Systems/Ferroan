// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Dialog `GroupNotice` and the one packet the circuit posts for it (Q942, row
//! P5.28a).
//!
//! A notice is sent as an instant message, not as a capability call: the viewer
//! packs it as an `ImprovedInstantMessage` whose `MessageBlock.Dialog` is
//! `InstantMessageDialog.GroupNotice`, and it therefore arrives on the packet the
//! inventory-transfer dialogs and the group chat session's four already ride.
//! `circuit.rs`'s dialog switch is where it is read, and this module holds the
//! dialog's value and the shape of the post.
//!
//! The value is `InstantMessageDialog.GroupNotice`, measured by reflecting the
//! pin's own `UtopiaSkye.OpenMetaverse` 1.2.9 assembly
//! (`OpenMetaverse.Types` 1.2.9.41817) and recorded twice in
//! [fixtures/group-notices/group-notices.txt](../../../fixtures/group-notices/group-notices.txt):
//! `env dialog_group_notice=32`, which is what the enum answers, and case 11a's
//! `in dialog=32`, which is what the pin's own `OnGridInstantMessage` switch
//! (738-751 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) matches against
//! the same enum member. The region holds the one its neighbour reads —
//! `GroupNoticeRequested`, 37 — and the two 33 and 34 belong to Q771 (P5.29).
//!
//! The pin's arm is `GroupsModule.OnInstantMessage`'s `GroupNotice` case
//! (`Addons/OpenSim.Addons.Groups/GroupsModule.cs` 427-533), and the region's
//! port of it is `crates/ferroan-region/src/group_notice_send.rs`. A bare
//! `GroupsModule.cs` below is that file at the pin's revision.

use uuid::Uuid;

/// `InstantMessageDialog.GroupNotice`. The arm at `GroupsModule.cs` 427-533,
/// which 430 tests against `(byte)InstantMessageDialog.GroupNotice`, and the
/// switch case at 743 that the grid path reads.
pub const DIALOG_GROUP_NOTICE: u8 = 32;

/// One inbound group notice, as `HandlerImprovedInstantMessage`
/// (`LLClientView.cs` 9126-9149 at Pin10) builds the `GridInstantMessage` from
/// and the create path reads it.
///
/// These are the five fields the arm reads and no others. `im.dialog` is the
/// branch's own test and not a field, because one dialog has one post;
/// `im.imSessionID` is not read at all, the notice id being minted at 453 rather
/// than taken from the packet; and `im.fromAgentID`, `im.timestamp`,
/// `im.offline`, `im.Position`, `im.fromGroup`, `im.ParentEstateID` and
/// `im.RegionID` are none of them read by 427-533 — the sender is the circuit's
/// own agent (354), the stamp is the stored row's (1173), and the five the outgoing
/// message stamps for itself — `fromGroup`, `offline`, `Position`, `ParentEstateID`
/// and `RegionID` — are what `CreateGroupNoticeIM` writes at 1163-1167.
///
/// The three the pin's own scene constructor stamps are the region's to read, as
/// they are for `group_chat::Packet`.
#[derive(Clone, Debug, PartialEq)]
pub struct Packet {
    /// `remoteClient.AgentId` (354), the sender: the id the circuit matched
    /// against this connection, and not a field a sender could put in the block.
    /// 480 compares the decoded bucket's `owner_id` against it, and 503's
    /// `AddGroupNotice` takes it as the requesting agent.
    pub from_agent: Uuid,
    /// `im.toAgentID` (432), which the arm parses as the group:
    /// `UUID GroupID = new UUID(im.toAgentID)`. The viewer addresses the group,
    /// as it does a chat session.
    pub to_group: Uuid,
    /// `im.fromAgentName` (503), stored as the notice's sender name and read back
    /// onto every delivered message at 1174. `Util.FieldToString`, as
    /// `LLClientView.cs` 9132 reads it.
    pub from_agent_name: String,
    /// `im.message` (446), the body the arm splits at its first `|` into subject
    /// and message (446-451). `Utils.BytesToString`, as 9133 reads it.
    pub message: String,
    /// `im.binaryBucket` (458), whose first byte the arm tests for an attached
    /// item and which 467 then decodes. `MessageBlock.BinaryBucket` (9145),
    /// carried whole and not length-capped here: the decode bounds itself.
    pub bucket: Vec<u8>,
}
