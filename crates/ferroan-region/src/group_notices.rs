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
//     (`SetGroupAcceptNotices` 960-967, `GroupNoticesListRequest` 1024-1039,
//      `GroupNoticeRequest` 1144-1151, `CreateGroupNoticeIM` 1153-1207,
//      `OutgoingInstantMessage` 1656-1665, `GetActiveRootClient` 1466-1477,
//      the `m_groupNoticesEnabled` field 55 and its config read 87)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (`HandleSetGroupAcceptNotices` 12105-12116,
//      `HandleGroupNoticesListRequest` 12135-12167,
//      `HandleGroupNoticeRequest` 12169-12176, and the three registrations at
//      8688, 8691 and 8692, each `doAsync`)
//   Addons/OpenSim.Addons.Groups/GroupsExtendedData.cs
//     (`ExtendedGroupNoticeData` 75-99 and the six fields
//      `ToGroupNoticeData()` 87-100 copies out of it)
//   OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: the stored attachment name is cut to 255 bytes and reports
//   under `groups.notice-attachment-name`, where the pin's `name.CopyTo(bucket,
//   18)` (1186) writes whatever length the row holds; `OutgoingInstantMessage`'s
//   second branch (1666-1675), which hands a message to the transfer module when
//   no local root was found, is not installed here and the message is dropped
//   instead, as `instant_message_door.rs` records for Q847; the (37) is built
//   from one read of the notice rather than one per recipient, because the local
//   service's `GetGroupNotice` never reads the requesting agent
//   (`GroupsService.cs` 897-905); and the three packets are answered from this
//   module and not from the frame, which holds no group record.
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q767 (row P5.28): the region's answer to the three group notice packets.
//!
//! The pin's module is `GroupsModule`, `Addons/OpenSim.Addons.Groups/
//! GroupsModule.cs`, whose `Name` (215-217) is `Groups Module V2`. It starts on
//! `[Groups] Module` naming it, and the region's connector gate is the same test
//! [`super::group_bridge`] makes: `GroupsClient::registered`. With no connector
//! registered the pin's three handlers each return at their `m_GroupsModule is
//! null` test (12106-12107, 12137-12138, 12171-12172) and send nothing, so each
//! bridge below answers [`SceneReply::Missing`] and the circuit queues no packet.
//!
//! All three are registered `doAsync` at Pin10, so the circuit spawns them off
//! its serve loop as it does the (368), (237), (351) and (375), and none of them
//! answers from the frame: the rows come from the group connector and the one
//! message the (60) produces leaves on the instant-message door Q847 installed.
//!
//! The row's create path — an inbound `ImprovedInstantMessage` carrying dialog
//! [`DIALOG_GROUP_NOTICE`], its three refusals and its fan-out to the members in
//! this process — is not here. See [docs/found/Q767.md](../../../docs/found/Q767.md).

use super::*;
use ferroan_client::SceneGroupNotice;
use ferroan_scene::instant_message::OutboundMessage;
use ferroan_services::groups::NoticeInfo;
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
/// (1185-1186) into a `19 + name.Length` array with no cap, so the name a notice
/// was stored with decides the message's size; Ferroan cuts it at the same 255
/// bytes `Util.StringToBytes256` gives this row's two strings and reports the cut
/// under `groups.notice-attachment-name`. A name at or under the bound is written
/// byte for byte as the pin writes it.
const MAX_ATTACHMENT_NAME: usize = 255;

/// The bucket's fixed part: the two flag bytes, the sixteen-byte group id at
/// offset 2, and the name's NUL at offset 18. `CreateGroupNoticeIM` (1180-1200)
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
            records
                .into_iter()
                .map(|record| SceneGroupNotice {
                    notice_id: record.notice_id,
                    timestamp: record.timestamp,
                    from_name: record.from_name,
                    subject: record.subject,
                    has_attachment: record.has_attachment,
                    asset_type: record.attachment_type,
                })
                .collect(),
        ))
    })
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
/// composes. The pin sends the same to a name that matches nothing (1194-1203),
/// which is why a viewer cannot tell the two apart from the message alone.
///
/// There is no packet back. `HandleGroupNoticeRequest` is `void` after the module
/// call (12176), so the answer is [`SceneReply::Applied`] and the circuit queues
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
        // .SendInstantMessage(im)` for one agent (`frame.rs` 7313-7327). The
        // second branch (1666-1675), which would hand the message to the
        // transfer module for a member elsewhere, is not installed: Ferroan
        // holds one presence per agent, so a recipient with no viewer takes no
        // packet, which is what the frame's send does and what the pin's
        // `GetScenePresence` gate decides before it gets there.
        //
        // The post answers nothing and this task is not the frame loop, so
        // nothing here waits on the frame; a post that fails is a region fault
        // and is read out, not turned into a refusal the viewer cannot act on.
        if let Err(error) = frame.send_instant_message(
            agent,
            Box::new(ferroan_scene::instant_message::viewer_message(&message)),
        ) {
            tracing::warn!("ferroan-region: group notice message post failed: {error}");
        }
        Ok(SceneReply::Applied)
    })
}

/// `LLClientView.HandleSetGroupAcceptNotices` (12105-12116) for one (370): the
/// module's `SetGroupAcceptNotices` (960-967), which writes the member's own two
/// choices through `IGroupsData.UpdateMembership`.
///
/// The handler reads `Data.GroupID`, `Data.AcceptNotices` and
/// `NewData.ListInProfile`; it never reads `AgentData.AgentID`, which the
/// circuit's own generated `valid_packet_ids` has already matched against the
/// circuit's agent. The module passes the requesting agent's text as *both* the
/// caller and the principal (962), so the service's `SameAgent` guard
/// (`GroupsService.cs` 869) is the only test between a viewer and a write to its
/// own membership row — and there is no power test at all: holding
/// `GroupPowers.ReceiveNotices` or `SendNotices` is not required to change either
/// flag. A member who is not in the group has its write refused by the store's
/// own row lookup (871-877) and the answer here is a refusal, which the pin's
/// `void` method never gives; the pin's caller sees nothing either way.
///
/// Nothing goes back to the viewer. The packet is a write, and the read that
/// shows the result is the next (58) or the profile's membership rows.
pub(super) fn group_set_accept_notices(
    groups: GroupsClient,
    agent: Uuid,
    group: Uuid,
    accept_notices: bool,
    list_in_profile: bool,
) -> SceneAnswer {
    if !groups.registered() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    SceneAnswer::wait(async move {
        let principal = agent.to_string();
        match groups
            .update_membership(agent, &principal, group, accept_notices, list_in_profile)
            .await
        {
            Ok(()) => Ok(SceneReply::Applied),
            Err(error) => {
                tracing::error!("ferroan-region: group notice choice write failed: {error}");
                Err(SceneRefused)
            }
        }
    })
}

/// `GroupsModule.CreateGroupNoticeIM` (1153-1207) for one message: the fields
/// every branch sets, then the stored notice's own, then the not-found branch's.
///
/// `recipient` is the pin's `agentID`, which the method uses as the message's
/// destination *and* as the agent its `GetGroupNotice` read names (1160, 1169).
/// A (60)'s requester is both, so one read serves one message here; the fan-out
/// the create path owes would read per member, as 517 does.
///
/// `dialog` is the caller's: the (60) passes
/// [`DIALOG_GROUP_NOTICE_REQUESTED`] (1148) and the create path's fan-out passes
/// `InstantMessageDialog.GroupNotice`, 32 (521).
fn notice_im(
    recipient: Uuid,
    notice: Uuid,
    dialog: u8,
    info: Option<&NoticeInfo>,
) -> OutboundMessage {
    let Some(info) = info else {
        // 1194-1203: "Group Notice {0} not found, composing empty message." The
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
        // `msg.fromAgentID = info.GroupID.Guid;` (1174): the message comes from
        // the group and not from the agent who posted it, which is what lets a
        // viewer show it under the group's name.
        from_agent_id: info.group_id,
        from_agent_name: record.from_name.clone(),
        to_agent_id: recipient,
        dialog,
        from_group: true,
        // `msg.message = info.noticeData.Subject + "|" + info.Message;` (1177):
        // the body joins the two stored fields with a `|` again, the same
        // separator the create path split the posted body on at 494-495.
        message: format!("{}|{}", record.subject, info.message),
        im_session_id: notice,
        offline: 1,
        position: [0.0; 3],
        binary_bucket: notice_bucket(info),
        parent_estate_id: 0,
        region_id: Uuid::nil(),
        // `msg.timestamp = info.noticeData.Timestamp;` (1175): the stored
        // `TMStamp`, and not the second the message was built.
        timestamp: record.timestamp,
    }
}

/// The `binaryBucket` `CreateGroupNoticeIM` builds (1179-1201), both branches
/// and the group id both write.
///
/// The layout is the pin's own, byte for byte: `[0]` the has-attachment flag,
/// `[1]` the attachment type, `[2..18]` the group id, `[18..]` the name and one
/// trailing NUL, in `19 + name.len()` bytes with an attachment and `19` without.
/// Two details are easy to get wrong and are measured rather than assumed:
///
/// * `info.GroupID.ToBytes(bucket, 2)` (1204) runs on **both** branches, after
///   the flag bytes and before the name, so the no-attachment bucket is nineteen
///   zero bytes with the id in the middle and a NUL at 18, not an empty array.
///   Only the not-found branch at 1201 sends an empty bucket.
/// * The pin's `UUID.ToBytes(Byte[], Int32)` writes the identifier in the
///   string's own byte order — RFC 4122 big-endian, which is what
///   [`Uuid::as_bytes`] already is — measured on the pin's own
///   `UtopiaSkye.OpenMetaverse` 1.2.9 assembly
///   (`OpenMetaverse.Types` 1.2.9.41817) over three identifiers whose hex
///   differs in every group. It is **not** the .NET `Guid.ToByteArray()`
///   mixed-endian layout, which would reverse the first four groups.
fn notice_bucket(info: &NoticeInfo) -> Vec<u8> {
    let record = &info.record;
    let name = record.attachment_name.as_bytes();
    let name = if name.len() > MAX_ATTACHMENT_NAME {
        let cut = &name[..MAX_ATTACHMENT_NAME];
        ferroan_diag::hit(&ferroan_diag::Hit {
            id: ferroan_diag::GROUPS_NOTICE_ATTACHMENT_NAME,
            kind: ferroan_diag::Kind::Soft,
            configured: MAX_ATTACHMENT_NAME as u64,
            observed: name.len() as u64,
            action: ferroan_diag::Action::Truncate,
            route: "group-notices",
            agent_id: None,
        });
        cut
    } else {
        name
    };
    let mut bucket = vec![0u8; BUCKET_HEAD + name.len()];
    if record.has_attachment {
        bucket[0] = 1;
        bucket[1] = record.attachment_type;
    }
    bucket[2..18].copy_from_slice(info.group_id.as_bytes());
    if record.has_attachment {
        // Offset 18, not 19: the pin's `name.CopyTo(bucket, 18)` (1186) leaves
        // the array's last byte — index `18 + name.len()` — as the NUL the
        // no-attachment branch writes by hand at 1191.
        bucket[18..18 + name.len()].copy_from_slice(name);
    }
    bucket
}

/// `(uint)Util.UnixTimeSinceEpoch()` (1198), the not-found branch's stamp. The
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
