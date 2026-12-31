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

// Ported to Rust for Ferroan from
//   Addons/OpenSim.Addons.Groups/GroupsModule.cs
//     (`GroupNoticesListRequest` 1024-1039, `GroupNoticeRequest` 1144-1151,
//      `CreateGroupNoticeIM` 1153-1207, `OutgoingInstantMessage` 1656-1674,
//      `GetActiveRootClient` 1466-1477, the `m_groupNoticesEnabled` field 55
//      and its config read 87)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (`HandleGroupNoticesListRequest` 12135-12167,
//      `HandleGroupNoticeRequest` 12169-12176, and the two registrations at
//      8691 and 8692, each `doAsync`)
//   Addons/OpenSim.Addons.Groups/GroupsExtendedData.cs
//     (`ExtendedGroupNoticeData` 75-99 and the six fields
//      `ToGroupNoticeData()` 87-98 copies out of it)
//   OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: the stored attachment name is cut to 255 bytes, floored onto
//   the character boundary at or below that bound, and reports under
//   `groups.notice-attachment-name`, where the pin's `name.CopyTo(bucket, 18)`
//   (1183) writes whatever length the row holds; `OutgoingInstantMessage`'s
//   second branch (1666-1673), which hands a message to the transfer module when
//   no local root was found, is not installed here and the message is dropped
//   instead, as `instant_message_door.rs` records for Q847; the (37) is built
//   from one read of the notice rather than one per recipient, because the local
//   service's `GetGroupNotice` never reads the requesting agent
//   (`GroupsService.cs` 897-905); and the two packets are answered from this
//   module and not from the frame, which holds no group record.
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q767 (row P5.28): the region's answer to the two group notice packets.
//!
//! The pin's module is `GroupsModule`, `Addons/OpenSim.Addons.Groups/
//! GroupsModule.cs`, whose `Name` (215-218) is `Groups Module V2`. It starts on
//! `[Groups] Module` naming it, and the region's connector gate is the same test
//! [`super::group_bridge`] makes: `GroupsClient::registered`. With no connector
//! registered the pin's two handlers each return at their `m_GroupsModule is
//! null` test (12137-12138, 12171-12172) and send nothing, so each bridge below
//! answers [`SceneReply::Missing`] and the circuit queues no packet.
//!
//! Both are registered `doAsync` at Pin10 (8691, 8692), so the circuit spawns
//! them off its serve loop as it does the (368), (237), (351) and (375), and
//! neither answers from the frame: the rows come from the group connector and
//! the one message the (60) produces leaves on the instant-message door Q847
//! installed.
//!
//! Two parts of the pin's module are not here, and neither belongs to this row.
//! The create path — an inbound `ImprovedInstantMessage` carrying dialog
//! `GroupNotice`, 32, which 522 passes — its three refusals, its fan-out to the
//! members in this process and the `OnGridInstantMessage` root delivery — is
//! **P5.28a (Q942)**, which adds that row by the manager's ruling of
//! 30 December 2026, and the (370) `SetGroupAcceptNotices` write (960-966)
//! belongs to P5.24c (Q759), whose row names its handler. See
//! [docs/found/Q767.md](../../../docs/found/Q767.md).

use super::*;
use ferroan_client::SceneGroupNotice;
use ferroan_scene::instant_message::OutboundMessage;
use ferroan_services::groups::{NoticeInfo, NoticeRecord};
use std::sync::Arc;

/// `InstantMessageDialog.GroupNoticeRequested`, the dialog `GroupNoticeRequest`
/// (1148) builds its message with. Measured by reflecting the pin's own
/// `UtopiaSkye.OpenMetaverse` 1.2.9 assembly (`OpenMetaverse.Types`
/// 1.2.9.41817), whose `InstantMessageDialog` also answers `GroupNotice` 32,
/// `GroupNoticeInventoryAccepted` 33, `GroupNoticeInventoryDeclined` 34 and
/// `GroupInvitation` 3 — the last of which
/// [`super::groups`] and `ferroan_services::groups::hg` already carry.
pub const DIALOG_GROUP_NOTICE_REQUESTED: u8 = 37;

/// The longest stored attachment name a notice's bucket carries. The pin writes
/// `System.Text.Encoding.UTF8.GetBytes(info.noticeData.AttachmentName)` whole
/// (1179-1183) into a `19 + name.Length` array with no cap, so the name a notice
/// was stored with decides the message's size; Ferroan cuts it at the same 255
/// bytes `Util.StringToBytes256` gives this row's two strings and reports the cut
/// under `groups.notice-attachment-name`. A name at or under the bound is written
/// byte for byte as the pin writes it. The bound counts bytes and the column it
/// reads counts characters — `varchar(128)` at `os_groups_Store.migrations` 73 —
/// so a cut floors onto the character boundary at or below 255 and never splits
/// the name's last character.
const MAX_ATTACHMENT_NAME: usize = 255;

/// The bucket's fixed part: the two flag bytes, the sixteen-byte group id at
/// offset 2, and the name's NUL at offset 18. `CreateGroupNoticeIM` (1177-1194)
/// builds `19 + name.Length` bytes with an attachment and `19` without.
const BUCKET_HEAD: usize = 19;

/// `LLClientView.HandleGroupNoticesListRequest` (12135-12167) for one (58): the
/// module's `GroupNoticesListRequest` (1024-1039), which reads every stored
/// notice of the group and converts each through `ToGroupNoticeData()`.
///
/// **No membership test.** The method carries the pin's own un-actioned question
/// at 1028 — `// ToDo: check if agent is a member of group and is allowed to see
/// notices?` — and asks `GetGroupNotices` for the group whatever the requester's
/// relation to it is. `GroupsService.GetGroupNotices` (907-922) tests nothing
/// either, so a viewer who is not a member of the group reads its notice
/// subjects, senders and timestamps from this region. That is the pin's
/// behaviour and the row names it ("The region list request does not check
/// membership first (the comment at 1028)"); adding the gate would be a change
/// against the pin and belongs to a recorded decision, not to this row.
///
/// The rows answer in the order the connector returned them. The pin sorts
/// nothing here and `groups.notice-list-rows` has already bounded and ordered the
/// read on the service's side, so this bridge only carries them across.
pub(super) fn group_notices_list(groups: GroupsClient, agent: Uuid, group: Uuid) -> SceneAnswer {
    if !groups.registered() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    SceneAnswer::wait(async move {
        let records = match groups.group_notices(agent, group).await {
            Ok(records) => records,
            Err(error) => {
                tracing::error!("ferroan-region: group notice list lookup failed: {error}");
                return Err(SceneRefused);
            }
        };
        Ok(SceneReply::GroupNotices(
            records.into_iter().map(notice_row).collect(),
        ))
    })
}

/// `ExtendedGroupNoticeData.ToGroupNoticeData()` (`GroupsExtendedData.cs`
/// 87-98) for one stored notice: the six fields it copies out, and the three it
/// does not — `AttachmentName`, `AttachmentItemID` and `AttachmentOwnerID` stay
/// on the stored row and never reach the (59), which is why [`SceneGroupNotice`]
/// carries no attachment name for a notice that has one.
fn notice_row(record: NoticeRecord) -> SceneGroupNotice {
    SceneGroupNotice {
        notice_id: record.notice_id,
        timestamp: record.timestamp,
        from_name: record.from_name,
        subject: record.subject,
        has_attachment: record.has_attachment,
        asset_type: record.attachment_type,
    }
}

/// `LLClientView.HandleGroupNoticeRequest` (12169-12176) for one (60): the
/// module's `GroupNoticeRequest` (1144-1151), which builds the `GroupNoticeRequested`
/// message for the notice the packet named and hands it to
/// `OutgoingInstantMessage` (1656-1665).
///
/// The handler reads `Data.GroupNoticeID` and nothing else, and the module's own
/// read carries no permission test — `GroupsService.GetGroupNotice` (897-905)
/// takes the requesting agent and ignores it on the local arm — so any viewer who
/// reaches this region and names a notice id gets that notice's subject, its
/// message and its attachment's name, or the empty message the not-found branch
/// composes. The pin sends the same to a name that matches nothing (1196-1204),
/// which is why a viewer cannot tell the two apart from the message alone.
///
/// There is no packet back. `HandleGroupNoticeRequest` is `void` after the module
/// call (12175), so the answer is [`SceneReply::Applied`] and the circuit queues
/// nothing; the message leaves on the door.
pub(super) fn group_notice_request(
    groups: GroupsClient,
    frame: Arc<ferroan_scene::TerrainFrame>,
    agent: Uuid,
    notice: Uuid,
) -> SceneAnswer {
    if !groups.registered() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    SceneAnswer::wait(async move {
        let info = match groups.group_notice(agent, notice).await {
            Ok(info) => info,
            Err(error) => {
                tracing::error!("ferroan-region: group notice lookup failed: {error}");
                return Err(SceneRefused);
            }
        };
        let message = notice_im(agent, notice, DIALOG_GROUP_NOTICE_REQUESTED, info.as_ref());
        // `OutgoingInstantMessage` (1656-1665) asks `GetActiveRootClient(msgTo)`
        // and sends to the root it finds. The requester of a (60) is by
        // definition on this circuit, so the local branch is the one that runs,
        // and `send_instant_message` is the frame's own `sp.ControllingClient
        // .SendInstantMessage(im)` for one agent (`TerrainFrame::send_instant_message`). The
        // second branch (1666-1673), which would hand the message to the
        // transfer module for a member elsewhere, is not installed: Ferroan
        // holds one presence per agent, so a recipient with no viewer takes no
        // packet, which is what the frame's send does and what the pin's
        // `GetScenePresence` gate decides before it gets there.
        //
        // The post answers nothing and this task is not the frame loop, so
        // nothing here waits on the frame; a post that fails is a region fault
        // and is read out, not turned into a refusal the viewer cannot act on.
        // The guard is `None`, as `instant_message_door.rs` passes it: Q754's
        // delivery permit charges a fan-out that walks the members, and a (60)
        // builds one message for one requester, which is the pin's single
        // `localClient.SendInstantMessage(msg)` at 1664 and not the loop's at 526.
        if let Err(error) = frame.send_instant_message(
            agent,
            Box::new(ferroan_scene::instant_message::viewer_message(&message)),
            None,
        ) {
            tracing::warn!("ferroan-region: group notice message post failed: {error}");
        }
        Ok(SceneReply::Applied)
    })
}

/// `GroupsModule.CreateGroupNoticeIM` (1153-1207) for one message: the fields
/// every branch sets, then the stored notice's own, then the not-found branch's.
///
/// `recipient` is the pin's `agentID`, which the method uses as the message's
/// destination *and* as the agent its `GetGroupNotice` read names (1161, 1169).
/// A (60)'s requester is both, so one read serves one message there.
///
/// The create path's fan-out is not that shape, and Q942's replay of case 6 is the
/// witness: 522 calls `CreateGroupNoticeIM` with `UUID.Zero` as the requesting
/// agent, so the read 1169 makes names the zero agent and not the member
/// (`get_group_notice_requests=requesting_agent=00000000-0000-0000-0000-000000000000`),
/// and 523 then overwrites the message's destination with the member's. The two
/// therefore part company on that path: the read is per delivered member — case 5
/// records three `GetGroupNotice` for its three — and none of them names anyone.
/// The read has no permission test (`GroupsService.cs` 897-905), so a zero
/// requester costs nothing and is what the pin pays.
///
/// `dialog` is the caller's: the (60) passes
/// [`DIALOG_GROUP_NOTICE_REQUESTED`] (1148) and the create path's fan-out
/// (`crates/ferroan-region/src/group_notice_send.rs`, Q942) passes
/// `InstantMessageDialog.GroupNotice`, 32 (522).
pub(super) fn notice_im(
    recipient: Uuid,
    notice: Uuid,
    dialog: u8,
    info: Option<&NoticeInfo>,
) -> OutboundMessage {
    let Some(info) = info else {
        // 1196-1204: "Group Notice {0} not found, composing empty message." The
        // session id and the destination are still the notice's and the
        // requester's, `fromGroup` and `offline` are still set, and the four
        // fields the read would have filled are empty — with a wall-clock second
        // in place of the stored stamp, since there is no row to take one from.
        return OutboundMessage {
            from_agent_id: Uuid::nil(),
            from_agent_name: String::new(),
            to_agent_id: recipient,
            dialog,
            from_group: true,
            message: String::new(),
            im_session_id: notice,
            offline: 1,
            position: [0.0; 3],
            binary_bucket: Vec::new(),
            parent_estate_id: 0,
            region_id: Uuid::nil(),
            timestamp: unix_seconds(),
        };
    };
    let record = &info.record;
    OutboundMessage {
        // `msg.fromAgentID = info.GroupID.Guid;` (1172): the message comes from
        // the group and not from the agent who posted it, which is what lets a
        // viewer show it under the group's name.
        from_agent_id: info.group_id,
        from_agent_name: record.from_name.clone(),
        to_agent_id: recipient,
        dialog,
        from_group: true,
        // `msg.message = info.noticeData.Subject + "|" + info.Message;` (1175):
        // the body joins the two stored fields with a `|` again, the same
        // separator the create path split the posted body on at 446-451.
        message: format!("{}|{}", record.subject, info.message),
        im_session_id: notice,
        offline: 1,
        position: [0.0; 3],
        binary_bucket: notice_bucket(info),
        parent_estate_id: 0,
        region_id: Uuid::nil(),
        // `msg.timestamp = info.noticeData.Timestamp;` (1173): the stored
        // `TMStamp`, and not the second the message was built.
        timestamp: record.timestamp,
    }
}

/// The `binaryBucket` `CreateGroupNoticeIM` builds (1177-1194), both branches
/// and the group id both write.
///
/// The layout is the pin's own, byte for byte: `[0]` the has-attachment flag,
/// `[1]` the attachment type, `[2..18]` the group id, `[18..]` the name and one
/// trailing NUL, in `19 + name.len()` bytes with an attachment and `19` without.
/// Two details are easy to get wrong and are measured rather than assumed:
///
/// * `info.GroupID.ToBytes(bucket, 2)` (1193) runs on **both** branches, after
///   the flag bytes and before the name, so the no-attachment bucket is nineteen
///   zero bytes with the id in the middle and a NUL at 18, not an empty array.
///   Only the not-found branch at 1203 sends an empty bucket.
/// * The pin's `UUID.ToBytes(Byte[], Int32)` writes the identifier in the
///   string's own byte order — RFC 4122 big-endian, which is what
///   [`Uuid::as_bytes`] already is — measured on the pin's own
///   `UtopiaSkye.OpenMetaverse` 1.2.9 assembly
///   (`OpenMetaverse.Types` 1.2.9.41817) over three identifiers whose hex
///   differs in every group. It is **not** the .NET `Guid.ToByteArray()`
///   mixed-endian layout, which would reverse the first four groups.
fn notice_bucket(info: &NoticeInfo) -> Vec<u8> {
    let record = &info.record;
    // The pin reads the stored name *inside* its `HasAttachment` branch
    // (1177-1191) and sizes the array there, so a row that does not claim an
    // attachment answers the nineteen fixed bytes whatever the name column
    // holds, and a name is never cut for a notice that carries none. Ferroan
    // takes the length the same way: an empty slice unless the flag is set.
    let name: &[u8] = if !record.has_attachment {
        &[]
    } else {
        let stored = record.attachment_name.as_bytes();
        if stored.len() > MAX_ATTACHMENT_NAME {
            // The bound counts bytes and the column counts characters, so the
            // name that reaches the cut is often multibyte: the pin declares
            // `AttachmentName` `varchar(128)` (`os_groups_Store.migrations` 73
            // at Pin10 `7dbaf74dd6`) and encodes it whole at 1179, and 128
            // two-byte characters are 256 UTF-8 bytes. `stored[..255]` inside
            // such a name splits its last character in half, and the bucket a
            // half character goes into is read back as text, so the cut floors
            // onto the character boundary at or below the bound instead. That
            // boundary is never more than three bytes below it — a UTF-8
            // continuation byte is `0x80..=0xBF` and every walk stops at the
            // lead byte above it — and never below the bound's own start.
            let mut cut = MAX_ATTACHMENT_NAME;
            while !record.attachment_name.is_char_boundary(cut) {
                cut -= 1;
            }
            ferroan_diag::hit(&ferroan_diag::Hit {
                id: ferroan_diag::GROUPS_NOTICE_ATTACHMENT_NAME,
                kind: ferroan_diag::Kind::Soft,
                configured: MAX_ATTACHMENT_NAME as u64,
                observed: stored.len() as u64,
                action: ferroan_diag::Action::Truncate,
                route: "group-notices",
                agent_id: None,
            });
            &stored[..cut]
        } else {
            stored
        }
    };
    let mut bucket = vec![0u8; BUCKET_HEAD + name.len()];
    if record.has_attachment {
        bucket[0] = 1;
        bucket[1] = record.attachment_type;
        // Offset 18, not 19: the pin's `name.CopyTo(bucket, 18)` (1183) leaves
        // the array's last byte — index `18 + name.len()` — as the NUL the
        // no-attachment branch writes by hand at 1190.
        bucket[18..18 + name.len()].copy_from_slice(name);
    }
    bucket[2..18].copy_from_slice(info.group_id.as_bytes());
    bucket
}

/// `(uint)Util.UnixTimeSinceEpoch()` (1200), the not-found branch's stamp. The
/// pin's helper is wall-clock seconds since the epoch as a `uint`; a clock behind
/// the epoch answers zero and one past 2106 saturates, neither of which the pin's
/// cast would notice and neither of which may panic here.
fn unix_seconds() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            u32::try_from(since.as_secs()).unwrap_or(u32::MAX)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// An identifier whose hex differs in every group, so a reversed, swapped or
    /// mixed-endian write cannot pass for the pin's.
    fn group() -> Uuid {
        Uuid::parse_str("12345678-9abc-def0-1234-56789abcdef0").expect("a test identifier")
    }

    fn notice(has_attachment: bool, name: &str) -> NoticeInfo {
        NoticeInfo {
            record: NoticeRecord {
                notice_id: Uuid::parse_str("00000000-0000-0000-0000-0000000000aa")
                    .expect("a test identifier"),
                timestamp: 1_700_000_000,
                from_name: "Resident Editor".to_owned(),
                subject: "The subject".to_owned(),
                has_attachment,
                attachment_item_id: Uuid::nil(),
                attachment_name: name.to_owned(),
                attachment_type: 7,
                attachment_owner_id: "resident".to_owned(),
            },
            group_id: group(),
            message: "The message".to_owned(),
        }
    }

    /// The with-attachment bucket, byte for byte what the pin's own assembly
    /// produced: the same group, the same type and the same six-byte name run
    /// through `CreateGroupNoticeIM`'s two `CopyTo` calls and
    /// `UUID.ToBytes(bucket, 2)` on `OpenMetaverse.Types` 1.2.9.41817 answered
    /// `0107123456789abcdef0123456789abcdef048656c6c6f2100` — flag, type, the
    /// identifier in its own order, `Hello!`, and the one NUL the `19 + n` array
    /// leaves past the name.
    #[test]
    fn the_bucket_is_the_bytes_the_pins_assembly_produced() {
        let bucket = notice_bucket(&notice(true, "Hello!"));
        assert_eq!(
            hex(&bucket),
            "0107123456789abcdef0123456789abcdef048656c6c6f2100"
        );
        assert_eq!(bucket.len(), 19 + "Hello!".len());
        assert_eq!(&bucket[2..18], group().as_bytes());
        assert_eq!(&bucket[18..24], b"Hello!");
        assert_eq!(bucket[24], 0, "the one NUL the array leaves past the name");
    }

    /// The no-attachment branch is nineteen bytes and not an empty array: the
    /// flag byte, the type byte and the NUL at 18 are written by hand at
    /// `GroupsModule.cs` 1188-1190, and `info.GroupID.ToBytes(bucket, 2)` at
    /// 1193 runs after the branch and so writes the identifier into all three.
    /// Only the not-found branch at 1203 sends an empty bucket.
    #[test]
    fn the_plain_bucket_is_nineteen_bytes_with_the_identifier_in_it() {
        let bucket = notice_bucket(&notice(false, ""));
        let id = group();
        assert_eq!(bucket.len(), 19);
        assert_eq!(
            hex(&bucket),
            format!("0000{}00", hex(id.as_bytes())),
            "the two flag bytes, the identifier at offset 2, and the NUL at 18"
        );
    }

    /// A row that claims no attachment answers the pin's nineteen bytes even when
    /// its name column holds text, because the pin sizes the array inside its
    /// `HasAttachment` branch (1177-1191) and never reads the column on the other
    /// one. The create path cannot store that pair — it writes the name from the
    /// item it holds only alongside the flag (503-508) — so what this witnesses is
    /// the branch rather than a row a viewer can reach, and it is why the bound
    /// reports a cut only for a notice that carries an attachment.
    #[test]
    fn a_row_that_claims_no_attachment_answers_nineteen_bytes_whatever_its_name_holds() {
        // The binary's one gate over `ferroan-diag`'s store (Q958), held to the
        // end of the body so that the clear below and the readout read after it
        // cannot be split by another test's clear; `crate::diag_serial` says why
        // one gate and not this module's own.
        let _diag = crate::diag_serial::hold();
        ferroan_diag::reset_run();
        let bucket = notice_bucket(&notice(false, "A name the row should not carry"));
        assert_eq!(
            bucket.len(),
            BUCKET_HEAD,
            "the pin allocates 19 on this branch"
        );
        assert_eq!(bucket[0], 0);
        assert_eq!(bucket[1], 0, "the type byte stays zero with no attachment");
        assert_eq!(&bucket[2..18], group().as_bytes());
        assert_eq!(bucket[18], 0);
        assert!(
            !ferroan_diag::render().contains(ferroan_diag::GROUPS_NOTICE_ATTACHMENT_NAME),
            "a name the notice does not carry reported a cut"
        );
    }

    /// A stored name past the bound is cut and reported, and the cut still leaves
    /// the pin's nineteen fixed bytes and the identifier where the pin puts them.
    #[test]
    fn a_long_stored_name_is_cut_and_reported() {
        // The binary's one gate over `ferroan-diag`'s store (Q958), held to the
        // end of the body so that the clear below and the readout read after it
        // cannot be split by another test's clear; `crate::diag_serial` says why
        // one gate and not this module's own.
        let _diag = crate::diag_serial::hold();
        ferroan_diag::reset_run();
        let long = "n".repeat(MAX_ATTACHMENT_NAME + 40);
        let bucket = notice_bucket(&notice(true, &long));
        assert_eq!(bucket.len(), BUCKET_HEAD + MAX_ATTACHMENT_NAME);
        assert_eq!(
            &bucket[18..18 + MAX_ATTACHMENT_NAME],
            b"n".repeat(MAX_ATTACHMENT_NAME).as_slice()
        );
        assert_eq!(bucket[18 + MAX_ATTACHMENT_NAME], 0);
        assert_eq!(bucket[1], 7);
        assert!(
            ferroan_diag::render().contains(ferroan_diag::GROUPS_NOTICE_ATTACHMENT_NAME),
            "the cut reported nothing under its own id"
        );
    }

    /// A name the pin's own column holds whole is cut on a character boundary,
    /// not through one. The bound counts bytes and `AttachmentName` counts
    /// characters — `varchar(128)`, `os_groups_Store.migrations` 73 at Pin10
    /// `7dbaf74dd6` — so 128 two-byte characters are 256 UTF-8 bytes, a name the
    /// pin stores and `Encoding.UTF8.GetBytes` (1179) encodes whole, and
    /// `stored[..255]` lands on the second byte of its last character. The cut
    /// floors below the bound instead, so what the bucket carries is 127 whole
    /// characters and valid UTF-8; the rule is the pin's own library's, recorded
    /// at `fixtures/alert-bytes/str2bytes.txt` cases `mb-exact-255` and
    /// `mb-straddle`, where `Utils.StringToBytes(str, 255)` answers 254 bytes —
    /// 253 of text on a character boundary and the NUL — for both a 255- and a
    /// 257-byte input whose last character straddles the bound. The bucket's
    /// bound is 255 bytes of name with no terminator counted inside it, so the
    /// name here is 254 and the array is the pin's `19 + name.Length` with its
    /// trailing NUL at 272.
    #[test]
    fn a_multibyte_name_is_cut_on_a_character_boundary() {
        // The binary's one gate over `ferroan-diag`'s store (Q958), held to the
        // end of the body so that the clear below and the readout read after it
        // cannot be split by another test's clear; `crate::diag_serial` says why
        // one gate and not this module's own.
        let _diag = crate::diag_serial::hold();
        ferroan_diag::reset_run();
        // 128 characters, the pin column's own width, two bytes each.
        let stored = "\u{e9}".repeat(128);
        assert_eq!(stored.len(), 256, "the input is two bytes a character");
        let bucket = notice_bucket(&notice(true, &stored));
        let name = &bucket[18..bucket.len() - 1];
        assert!(
            std::str::from_utf8(name).is_ok(),
            "the emitted name is not UTF-8: {name:?}"
        );
        assert_eq!(
            std::str::from_utf8(name).expect("the assert above checked it"),
            "\u{e9}".repeat(127),
            "the cut keeps the whole characters below the bound"
        );
        assert_eq!(bucket.len(), BUCKET_HEAD + 254);
        assert_eq!(bucket[bucket.len() - 1], 0, "the trailing NUL stays");
        assert_eq!(&bucket[2..18], group().as_bytes());
        assert_eq!(bucket[0], 1);
        assert_eq!(bucket[1], 7);
        assert!(
            ferroan_diag::render().contains(ferroan_diag::GROUPS_NOTICE_ATTACHMENT_NAME),
            "the cut reported nothing under its own id"
        );
    }

    /// The name at the bound is written whole and reports nothing: the bound is
    /// not an off-by-one that cuts a name it should keep.
    #[test]
    fn a_name_at_the_bound_is_written_whole() {
        // The binary's one gate over `ferroan-diag`'s store (Q958), held to the
        // end of the body so that the clear below and the readout read after it
        // cannot be split by another test's clear; `crate::diag_serial` says why
        // one gate and not this module's own.
        let _diag = crate::diag_serial::hold();
        ferroan_diag::reset_run();
        let at = "n".repeat(MAX_ATTACHMENT_NAME);
        let bucket = notice_bucket(&notice(true, &at));
        assert_eq!(bucket.len(), BUCKET_HEAD + MAX_ATTACHMENT_NAME);
        assert_eq!(&bucket[18..18 + MAX_ATTACHMENT_NAME], at.as_bytes());
        assert_eq!(bucket[18 + MAX_ATTACHMENT_NAME], 0);
        assert!(
            !ferroan_diag::render().contains(ferroan_diag::GROUPS_NOTICE_ATTACHMENT_NAME),
            "a name at the bound reported a cut"
        );
    }

    /// `CreateGroupNoticeIM`'s stored-notice branch (1170-1194): the message
    /// comes from the group and not from the poster, the body joins the two
    /// stored fields with a `|`, the session id is the notice's, and the stamp is
    /// the stored one and not the second the message was built.
    #[test]
    fn the_message_carries_the_group_as_its_sender_and_the_two_fields_joined() {
        let recipient = Uuid::parse_str("00000000-0000-0000-0000-0000000000bb").expect("an id");
        let notice_id = Uuid::parse_str("00000000-0000-0000-0000-0000000000aa").expect("an id");
        let info = notice(true, "Hello!");
        let message = notice_im(
            recipient,
            notice_id,
            DIALOG_GROUP_NOTICE_REQUESTED,
            Some(&info),
        );
        assert_eq!(message.from_agent_id, group());
        assert_eq!(message.from_agent_name, "Resident Editor");
        assert_eq!(message.to_agent_id, recipient);
        assert_eq!(message.dialog, 37);
        assert!(message.from_group);
        assert_eq!(message.message, "The subject|The message");
        assert_eq!(message.im_session_id, notice_id);
        assert_eq!(message.offline, 1);
        assert_eq!(message.position, [0.0, 0.0, 0.0]);
        assert_eq!(message.parent_estate_id, 0);
        assert_eq!(message.region_id, Uuid::nil());
        assert_eq!(message.timestamp, 1_700_000_000);
        assert_eq!(message.binary_bucket.len(), BUCKET_HEAD + "Hello!".len());
    }

    /// The not-found branch (1196-1204): an empty message from a nil sender with
    /// an empty bucket, and a wall-clock second in place of a stamp there is no
    /// row to take. A viewer cannot tell this from a notice that exists, which is
    /// the pin's own shape and why the (60) needs no membership test to be safe
    /// from a wrong id — it gives away nothing it was not asked for.
    #[test]
    fn a_notice_that_is_not_there_answers_an_empty_message() {
        let recipient = Uuid::parse_str("00000000-0000-0000-0000-0000000000bb").expect("an id");
        let notice_id = Uuid::parse_str("00000000-0000-0000-0000-0000000000cc").expect("an id");
        let message = notice_im(recipient, notice_id, DIALOG_GROUP_NOTICE_REQUESTED, None);
        assert_eq!(message.from_agent_id, Uuid::nil());
        assert_eq!(message.from_agent_name, "");
        assert_eq!(message.to_agent_id, recipient);
        assert_eq!(message.dialog, 37);
        assert!(message.from_group);
        assert_eq!(message.message, "");
        assert_eq!(message.im_session_id, notice_id);
        assert_eq!(message.offline, 1);
        assert!(message.binary_bucket.is_empty());
        assert!(
            message.timestamp > 0,
            "the not-found branch stamps the second"
        );
    }

    /// The bridge that needs no frame answer [`SceneReply::Missing`] and reads
    /// nothing when no connector is registered, which is the pin's
    /// `m_GroupsModule is null` return at `LLClientView.cs` 12137-12138: no
    /// packet, and no error the viewer could act on. `group_notice_request`
    /// carries the same test at 12171-12172 and reads the frame it would post to
    /// only after it, so the two cannot differ in what an unregistered region
    /// does.
    #[tokio::test]
    async fn an_unregistered_connector_answers_nothing_at_all() {
        let groups = GroupsClient::default();
        assert!(!groups.registered());
        let answer = group_notices_list(groups, Uuid::nil(), Uuid::nil());
        assert!(matches!(answer.reply().await, Ok(SceneReply::Missing)));
    }

    /// `ToGroupNoticeData()`'s six fields, each read from the stored column its
    /// own name gives: the sender is `FromName` and not `Subject`, the subject is
    /// `Subject`, the type is `AttachmentType` and not the attachment's name,
    /// item or owner, and the flag is the stored one and not a constant.
    /// [`SceneGroupNotice`] has no field for the three the pin does not copy, so
    /// a row that carried one would not compile; what is pinned here is the
    /// source of each of the six.
    #[test]
    fn the_row_reads_each_of_the_six_fields_from_its_own_column() {
        let stored = notice(true, "The attachment name");
        let row = notice_row(stored.record);
        assert_eq!(
            row.notice_id,
            Uuid::parse_str("00000000-0000-0000-0000-0000000000aa").expect("an identifier")
        );
        assert_eq!(row.timestamp, 1_700_000_000);
        assert_eq!(row.from_name, "Resident Editor");
        assert_eq!(row.subject, "The subject");
        assert!(row.has_attachment);
        assert_eq!(row.asset_type, 7);

        let bare = notice(false, "").record;
        let bare_type = bare.attachment_type;
        let row = notice_row(bare);
        assert!(
            !row.has_attachment,
            "the flag is the stored one, not a constant"
        );
        assert_eq!(row.asset_type, bare_type);
    }

    /// One recorded case of `fixtures/group-notices/group-notices.txt`, read the
    /// way that file's own header says: a `case <id> <title>` line, then `in`
    /// and `out` lines of `key=value` pairs whose value runs to the end of the
    /// line. An `in` line carries several pairs at once and one of the rig's
    /// values holds a space, so a pair ends where the next `key=` begins.
    struct Recorded {
        pairs: Vec<(String, String)>,
    }

    impl Recorded {
        fn value(&self, key: &str) -> &str {
            self.pairs
                .iter()
                .find(|(found, _)| found == key)
                .unwrap_or_else(|| panic!("the recorded case has no {key}"))
                .1
                .as_str()
        }

        fn number(&self, key: &str) -> u32 {
            self.value(key).parse().unwrap_or_else(|error| {
                panic!("the recorded {key} is not a number: {error}");
            })
        }

        fn id(&self, key: &str) -> Uuid {
            Uuid::parse_str(self.value(key))
                .unwrap_or_else(|error| panic!("the recorded {key} is not an identifier: {error}"))
        }

        /// A recorded byte array, which the file's header says is uppercase hex
        /// with no separator and `-` for an empty or null one.
        fn bytes(&self, key: &str) -> Vec<u8> {
            let value = self.value(key);
            let value = value.strip_prefix('-').unwrap_or(value);
            assert_eq!(value.len() % 2, 0, "{key} holds an odd number of digits");
            value
                .as_bytes()
                .chunks(2)
                .map(|pair| {
                    let text = std::str::from_utf8(pair).expect("ascii hex");
                    u8::from_str_radix(text, 16)
                        .unwrap_or_else(|error| panic!("the recorded {key} is not hex: {error}"))
                })
                .collect()
        }

        fn flag(&self, key: &str) -> bool {
            match self.value(key) {
                "1" => true,
                "0" => false,
                other => panic!("the recorded {key} is neither 1 nor 0: {other}"),
            }
        }

        /// A key the case may not carry: the no-attachment case records no
        /// attachment name or type at all, which is the pin's own shape.
        fn optional(&self, key: &str) -> Option<&str> {
            self.pairs
                .iter()
                .find(|(found, _)| found == key)
                .map(|(_, value)| value.as_str())
        }
    }

    fn recorded(name: &str) -> Recorded {
        let text = include_str!("../../../fixtures/group-notices/group-notices.txt");
        let mut pairs = Vec::new();
        let mut inside = false;
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("case ") {
                inside = rest == name || rest.starts_with(&format!("{name} "));
                continue;
            }
            if !inside {
                continue;
            }
            let Some(body) = line
                .strip_prefix("in ")
                .or_else(|| line.strip_prefix("out "))
                .map(str::trim)
            else {
                continue;
            };
            let mut current: Option<(String, String)> = None;
            for word in body.split(' ') {
                match word.split_once('=') {
                    Some((key, value)) => {
                        if let Some(done) = current.replace((key.to_owned(), value.to_owned())) {
                            pairs.push(done);
                        }
                    }
                    None => {
                        let Some((_, value)) = current.as_mut() else {
                            panic!("a recorded value that begins with a space");
                        };
                        value.push(' ');
                        value.push_str(word);
                    }
                }
            }
            if let Some(done) = current {
                pairs.push(done);
            }
        }
        assert!(!pairs.is_empty(), "the fixture holds no case {name}");
        Recorded { pairs }
    }

    /// One value of the fixture's `rig` block: an input the oracle chose and
    /// then handed to the pin, which the case's own lines quote back.
    fn rig_value(key: &str) -> String {
        let text = include_str!("../../../fixtures/group-notices/group-notices.txt");
        let mut found = text
            .lines()
            .filter_map(|line| line.strip_prefix("rig "))
            .filter_map(|body| body.split_once('='))
            .filter(|(name, _)| *name == key)
            .map(|(_, value)| value.to_owned());
        found
            .next()
            .unwrap_or_else(|| panic!("the fixture's rig block has no {key}"))
    }

    fn recorded_info(case: &Recorded) -> NoticeInfo {
        NoticeInfo {
            record: NoticeRecord {
                notice_id: case.id("notice_id"),
                timestamp: case.number("timestamp"),
                from_name: rig_value("from_name"),
                subject: case.value("subject").to_owned(),
                has_attachment: case.flag("has_attachment"),
                attachment_item_id: Uuid::nil(),
                attachment_name: case
                    .optional("attachment_name")
                    .unwrap_or_default()
                    .to_owned(),
                attachment_type: case
                    .optional("attachment_type")
                    .map(|_| u8::try_from(case.number("attachment_type")).expect("a byte"))
                    .unwrap_or(0),
                attachment_owner_id: rig_value("sender"),
            },
            group_id: case.id("group"),
            message: case.value("message").to_owned(),
        }
    }

    fn dialog_of(case: &Recorded) -> u8 {
        u8::try_from(case.number("dialog")).expect("a recorded dialog fits a byte")
    }

    /// Case 7a of the fixture: the pinned `CreateGroupNoticeIM` (1177-1194)
    /// building the with-attachment message out of the rig's own group, notice,
    /// recipient, sender, subject, body, stamp and attachment, and the rig
    /// draining the datagram it produced. Ferroan's `notice_im` has to answer
    /// the same array with the same sixteen identifier bytes at 2 and the same
    /// name at 18, and every other field the case records.
    #[test]
    fn the_rigs_with_attachment_message_is_the_one_the_pin_recorded() {
        let case = recorded("7a");
        let info = recorded_info(&case);
        let message = notice_im(
            case.id("agent"),
            case.id("notice_id"),
            dialog_of(&case),
            Some(&info),
        );

        assert_eq!(
            message.binary_bucket,
            case.bytes("with_binary_bucket"),
            "the bucket is the array the rig drained off the pin's datagram"
        );
        assert_eq!(
            message.binary_bucket.len(),
            usize::try_from(case.number("with_binary_bucket_length")).expect("a recorded length"),
            "out bucket_length_is_19_plus_name_utf8=1"
        );
        assert_eq!(
            message.binary_bucket[0],
            u8::from(case.flag("bucket_0")),
            "out bucket_0: the has-attachment flag"
        );
        assert_eq!(
            message.binary_bucket[1],
            u8::try_from(case.number("bucket_1")).expect("a recorded type fits a byte"),
            "out bucket_1_is_the_attachment_type=1"
        );
        assert_eq!(
            &message.binary_bucket[2..18],
            case.bytes("group_id_at_2"),
            "out group_id_at_2: the identifier in its own byte order"
        );
        let mut named = rig_value("attachment_name").into_bytes();
        named.push(0);
        assert_eq!(
            &message.binary_bucket[18..],
            named,
            "out bucket_name_at_18_text, and the one NUL the 19 + n array leaves"
        );
        assert_eq!(
            String::from_utf8_lossy(&message.binary_bucket[18..18 + named.len() - 1]),
            case.value("bucket_name_at_18_text")
        );
        assert_eq!(
            message.from_agent_id, info.group_id,
            "out with_from_agent_id"
        );
        assert_eq!(message.to_agent_id, case.id("with_to_agent_id"));
        assert_eq!(message.dialog, dialog_of(&case));
        assert_eq!(message.from_group, case.flag("with_from_group"));
        assert_eq!(
            message.offline,
            u8::try_from(case.number("with_offline")).expect("a byte")
        );
        assert_eq!(
            message.parent_estate_id,
            case.number("with_parent_estate_id")
        );
        assert_eq!(message.position, [0.0; 3], "out with_position=0,0,0");
        assert_eq!(message.region_id, case.id("with_region_id"));
        assert_eq!(message.im_session_id, case.id("with_im_session_id"));
        assert_eq!(message.from_agent_name, case.value("with_from_agent_name"));
        assert_eq!(
            message.message,
            format!("{}|{}", case.value("subject"), case.value("message")),
            "out with_message joins the two stored fields again"
        );
        assert_eq!(message.timestamp, case.number("with_timestamp"));
    }

    /// Case 7b of the fixture: the same method with no attachment, whose branch
    /// (1185-1191) writes nineteen bytes by hand and still runs
    /// `info.GroupID.ToBytes(bucket, 2)` at 1193. The recorded array is the
    /// proof that the group id is in it and that nothing else is.
    #[test]
    fn the_rigs_plain_message_is_the_one_the_pin_recorded() {
        let case = recorded("7b");
        let info = recorded_info(&case);
        let message = notice_im(
            case.id("agent"),
            case.id("notice_id"),
            dialog_of(&case),
            Some(&info),
        );

        assert_eq!(
            message.binary_bucket,
            case.bytes("without_binary_bucket"),
            "the array the rig drained off the pin's plain-branch datagram"
        );
        assert_eq!(
            message.binary_bucket.len(),
            usize::try_from(case.number("without_binary_bucket_length"))
                .expect("a recorded length"),
            "out bucket_length_is_19=1"
        );
        assert!(case.flag("bucket_all_zero_except_the_group_id"));
        assert_eq!(
            &message.binary_bucket[2..18],
            case.bytes("group_id_at_2"),
            "the identifier is written on the plain branch too"
        );
        assert_eq!(message.binary_bucket[0], 0, "out bucket_0=0");
        assert_eq!(message.binary_bucket[1], 0, "out bucket_1=0");
        assert_eq!(message.binary_bucket[18], 0, "out bucket_18=0");
        assert_eq!(
            message.binary_bucket[..2],
            [0u8; 2],
            "the flag and the type the no-attachment branch zeroes by hand"
        );
        assert_eq!(
            message.from_agent_id, info.group_id,
            "out without_from_agent_id"
        );
        assert_eq!(message.timestamp, case.number("without_timestamp"));
        assert_eq!(
            message.message,
            format!("{}|{}", case.value("subject"), case.value("message")),
            "out without_message"
        );
    }

    /// Case 8 of the fixture: `GetGroupNotice` found nothing, so the pin sends
    /// the not-found message (1196-1204) — the same session and destination, a
    /// wall-clock second instead of a stored one, and the four fields the read
    /// would have filled left empty. Ferroan's `notice_im` answers `None` the
    /// same way, and the case records that the connector was asked for exactly
    /// the notice the rig told it to withhold.
    #[test]
    fn the_rigs_missing_notice_message_is_the_one_the_pin_recorded() {
        let case = recorded("8");
        let before = unix_seconds();
        let message = notice_im(
            case.id("agent"),
            case.id("notice_id"),
            dialog_of(&case),
            None,
        );
        let after = unix_seconds();

        assert!(
            message.binary_bucket.is_empty(),
            "out empty_binary_bucket=- : the not-found branch sends no bucket"
        );
        assert_eq!(
            message.binary_bucket.len(),
            case.number("empty_binary_bucket_length") as usize
        );
        assert_eq!(
            message.from_agent_id,
            Uuid::nil(),
            "out from_agent_id_is_zero=1"
        );
        assert_eq!(
            message.from_agent_name, "",
            "out from_agent_name_is_empty=1"
        );
        assert_eq!(message.message, "", "out message_is_empty=1");
        assert_eq!(message.to_agent_id, case.id("empty_to_agent_id"));
        assert_eq!(message.im_session_id, case.id("empty_im_session_id"));
        assert_eq!(message.dialog, dialog_of(&case));
        assert_eq!(message.from_group, case.flag("empty_from_group"));
        assert_eq!(
            message.offline,
            u8::try_from(case.number("empty_offline")).expect("a byte")
        );
        assert_eq!(message.region_id, case.id("empty_region_id"));
        assert_eq!(
            message.parent_estate_id,
            case.number("empty_parent_estate_id")
        );
        assert_eq!(message.position, [0.0; 3], "out empty_position=0,0,0");
        assert!(
            (before..=after).contains(&message.timestamp),
            "out timestamp_source=Util.UnixTimeSinceEpoch(): a wall-clock second, \
             not a stored one"
        );
        assert_ne!(
            message.timestamp,
            rig_value("stored_timestamp")
                .parse::<u32>()
                .expect("a recorded stamp"),
            "out timestamp_is_not_the_stored_one=1"
        );
        assert_eq!(
            case.value("get_group_notice_requests"),
            format!("requesting_agent={}", case.id("agent")),
            "the read the pin made and got nothing back from. The scanner lifts \
             the `notice_id=` this recorded line also carries into a pair of its \
             own, which is the identifier below."
        );
        assert_eq!(case.id("notice_id"), case.id("empty_im_session_id"));
    }
}
