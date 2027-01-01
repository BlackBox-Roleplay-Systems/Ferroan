// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Dialogs `GroupNoticeInventoryAccepted` and `GroupNoticeInventoryDeclined`, and
//! the one post the circuit makes for each (Q771, row P5.29).
//!
//! A notice's attachment is answered by the viewer that was sent the notice, not by
//! the one that sent it: the member who opens a notice either takes its item or
//! refuses it, and the viewer says which with one of these two dialogs on the same
//! `ImprovedInstantMessage` packet the create path rides. `HandlerImprovedInstantMessage`
//! (`LLClientView.cs` 9126-9149) builds the `GridInstantMessage` and raises
//! `OnInstantMessage` as it does for dialog 32, and the pin's `GroupsModule` then
//! reads the next two arms of that one handler: `GroupNoticeInventoryAccepted` at
//! `Addons/OpenSim.Addons.Groups/GroupsModule.cs` 535-587 and
//! `GroupNoticeInventoryDeclined` at 589-648, each behind the same
//! `m_groupNoticesEnabled` test 429 makes.
//!
//! The two values are `InstantMessageDialog.GroupNoticeInventoryAccepted` and
//! `GroupNoticeInventoryDeclined`, measured on the pin's own
//! `UtopiaSkye.OpenMetaverse` 1.2.9 assembly and recorded twice in
//! [fixtures/group-notices/group-notices.txt](../../../fixtures/group-notices/group-notices.txt):
//! `env dialog_group_notice_inventory_accepted=33` and
//! `env dialog_group_notice_inventory_declined=34`, the pair the Q942 note beside
//! [`DIALOG_GROUP_NOTICE`] leaves to this row. Case 11c already needed one of them
//! as a dialog the grid switch at 740-751 does *not* forward, so both are on the
//! fixture's `env` lines before this row adds a case that reaches either arm.
//!
//! The region's port of the two arms is
//! `crates/ferroan-region/src/group_notice_attachment.rs`, which holds the
//! attachment copy (`HoldNoticeAttachment`, 677 and 685-719) the create path calls
//! at 501 as well. A bare `GroupsModule.cs` below is that file at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`.

use uuid::Uuid;

/// `InstantMessageDialog.GroupNoticeInventoryAccepted`, the arm at
/// `GroupsModule.cs` 535-587, whose 537 tests it against
/// `(byte)InstantMessageDialog.GroupNoticeInventoryAccepted`.
pub const DIALOG_GROUP_NOTICE_INVENTORY_ACCEPTED: u8 = 33;

/// `InstantMessageDialog.GroupNoticeInventoryDeclined`, the arm at
/// `GroupsModule.cs` 589-648, whose 591 tests it against
/// `(byte)InstantMessageDialog.GroupNoticeInventoryDeclined`.
pub const DIALOG_GROUP_NOTICE_INVENTORY_DECLINED: u8 = 34;

/// One inbound accept or decline, as `HandlerImprovedInstantMessage`
/// (`LLClientView.cs` 9126-9149 at Pin10) builds the `GridInstantMessage` from and
/// the two arms read it.
///
/// These are the four fields the two arms read and no others, and the two arms read
/// different ones of them:
///
/// * `dialog` tells the region's port which arm to run, as it does the pin's
///   `if`/`else if` chain at 535 and 589.
/// * `from_agent` is `remoteClient.AgentId` (354), the id the circuit matched
///   against this connection and not a field a sender could put in the block. 576
///   gives it to `GiveInventoryItem` as the recipient and 602 takes it as the
///   decliner whose inventory the trashed item is read from.
/// * `notice` is `im.imSessionID`, which 539 and 593 both take as the notice's id.
///   Unlike the create path, whose 453 mints one, these two arms read the id the
///   viewer was sent: `CreateGroupNoticeIM` stamps the notice's id onto the message
///   at 1176-1178 and the viewer answers with it.
/// * `bucket` is the sixteen bytes 552-554 reads out of `im.binaryBucket`, and the
///   decline arm at 589-648 reads no part of the block at all.
///
/// Three the pin reads and keeps nothing are not carried. `im.toAgentID` is taken
/// at 568 into `giver` and overwritten by 570's `ParseUniversalUserIdentifier`
/// before anything reads it, so its value decides nothing; `im.message` and
/// `im.fromAgentName` are read by neither arm. `im.timestamp`, `im.offline`,
/// `im.Position`, `im.fromGroup`, `im.ParentEstateID` and `im.RegionID` are read by
/// neither either.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packet {
    /// The dialog byte, one of the two [`DIALOG_GROUP_NOTICE_INVENTORY_ACCEPTED`]
    /// and [`DIALOG_GROUP_NOTICE_INVENTORY_DECLINED`] admits.
    pub dialog: u8,
    /// `remoteClient.AgentId` (354): the viewer answering the notice.
    pub from_agent: Uuid,
    /// `im.imSessionID` (539, 593), the notice the viewer is answering.
    pub notice: Uuid,
    /// The folder the accept's copy lands in, as 552-554 reads it: `new
    /// UUID(im.binaryBucket, 0)` when the block is at least sixteen bytes long, and
    /// the zero id when it is null or shorter. `None` is therefore the same
    /// statement the pin's `if` at 553 makes, and the sixteen bytes are the whole
    /// of what 552-554 can decide from.
    ///
    /// Bounded here rather than carried whole as [`super::group_notice_send::Packet`'s
    /// bucket is](crate::GroupNoticeSendPacket): that one rides into an LLSD decode
    /// whose own budget is the bound, and this one has no decode behind it, so
    /// keeping the array a viewer sent would retain an outside length for a decision
    /// sixteen bytes decide. The packet's own size limit is still in front of both.
    ///
    /// [`super::group_notice_send::Packet`'s bucket is]: crate::GroupNoticeSendPacket
    pub bucket: Option<[u8; 16]>,
}

/// The sixteen bytes [`Packet::bucket`] carries: 553's `im.binaryBucket.Length >=
/// 16` and 554's `new UUID(im.binaryBucket, 0)`, read as the test and the first
/// sixteen units of the array and nothing further. A block that is null or shorter
/// than sixteen answers [`None`], which is 553's false and leaves 549's
/// `UUID folderID = UUID.Zero` standing.
///
/// `pub(crate)` because the circuit's dialog switch is the only caller: the bound is
/// taken where the array is still a borrow of the decoded block, and the region's
/// port — which holds the byte order 554 reads — never sees a longer one.
pub(crate) fn first_sixteen(bucket: &[u8]) -> Option<[u8; 16]> {
    if bucket.len() < 16 {
        return None;
    }
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&bucket[..16]);
    Some(bytes)
}
