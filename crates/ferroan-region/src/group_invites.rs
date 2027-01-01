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
//     (`InviteGroupRequest` 1403-1406, `InviteGroup` 1408-1456,
//      `OnInstantMessage` 342 with its group invitation arm at 358-421,
//      `OutgoingInstantMessage` 1656-1674, `GetActiveRootClient` 1466-1477,
//      `SendAgentGroupDataUpdate` 1537-1556)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (`HandleInviteGroupRequest` 12247-12260, the registration at 8700,
//      `HandlerImprovedInstantMessage` 9126-9149, `SendInstantMessage`
//      1167-1256)
//   Addons/OpenSim.Addons.Groups/Service/GroupsService.cs
//     (`AddAgentToGroup` 484-535, `RemoveAgentFromGroup` 537-553,
//      `AddAgentToGroupInvite` 555-589, `GetAgentToGroupInvite` 591-605,
//      `RemoveAgentToGroupInvite` 607-620)
//   Source/OpenSim.Region.CoreModules/Framework/UserManagement/
//     UserManagementModule.cs (`GetUserName` 399-404)
//   Source/OpenSim.Framework/Util.cs (`ParseUniversalUserIdentifier` 3928-4009)
//   OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: `InviteGroup`'s `m_msgTransferModule != null` test (1428) is
//   not written, because Ferroan's region holds one instant-message door and Q847
//   installed it, and `OutgoingInstantMessage`'s second branch (1666-1673), which
//   hands a message to the transfer module when no local root was found, is not
//   installed — `group_notices.rs` records the same for Q767 and
//   `instant_message_door.rs` for Q847; a recipient with no viewer takes no
//   packet here as it takes none there. The pin reads the inviting agent's name
//   through `IUserManagement.GetUserName` (1412), whose Ferroan counterpart is
//   [`NameSource::account`] with the same `"UnknownUMM2 " + id` fallback (403),
//   and its `m_sceneList[0].RegionInfo.RegionID` (1413, 1448) from the region's
//   config id, which is the value `im_region_id_of` answers when no loaded
//   section names one and which the frame's `set_im_region` is not readable from
//   a bridge. The (349) is refused whole past 64 `InviteData` blocks under
//   `client.group-invites`, where the pin's `foreach` (12253) bounds nothing, and
//   the accept's `GetActiveRootClient(invitee)` (404) is the circuit's own agent,
//   because 375 has already shown the message is its own. `docs/found/Q760.md`
//   records the first and the third.
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q760 (row P5.26): the region's answer to a group invite and to the two
//! dialogs that accept or decline one.
//!
//! The pin's module is `GroupsModule`, `Addons/OpenSim.Addons.Groups/
//! GroupsModule.cs`. Its invite half is `InviteGroupRequest` (1403-1406) over
//! `InviteGroup` (1408-1456), reached from `HandleInviteGroupRequest`
//! (`LLClientView.cs` 12247-12260) once per `InviteData` block; its response half
//! is the group invitation arm of `OnInstantMessage` (358-421), reached from
//! `HandlerImprovedInstantMessage` (9126-9149) on a (254) carrying dialog
//! `GroupInvitationAccept` 35 or `GroupInvitationDecline` 36. The connector gate
//! is the same test [`super::group_bridge`] and [`super::group_notices`] make:
//! [`GroupsClient::registered`]. With no connector the pin's handler returns at
//! its `m_GroupsModule is null` test (12249) and `OnInstantMessage` never reaches
//! 358, so each bridge below answers [`SceneReply::Missing`] and the circuit
//! queues no packet.
//!
//! **No reply packet, on either half.** `HandleInviteGroupRequest` is a `void`
//! delegate over `InviteGroup`'s `bool` and discards it (12255-12258, 1455), and
//! `OnInstantMessage`'s arm sends nothing but the two instant messages and the
//! group data update below. That is the row's own closing condition — "Closes on
//! no reply packet" — and it is why the (349)'s circuit post carries no answer
//! and the two dialogs' post carries a [`SceneReply::InviteResult`] the serve
//! loop turns into at most one packet.
//!
//! The accept's `SendAgentGroupDataUpdate(inviteeClient, true)` (404, 407) needs
//! no second circuit. 375 requires `im.fromAgentID == invitee`, and
//! `im.fromAgentID` is the (254)'s own `AgentData.AgentID` (`LLClientView.cs`
//! 9136), which the circuit's `valid_packet_ids` already matched against this
//! connection — so the invitee *is* the agent who sent the dialog, and the (404)
//! goes back on the circuit the accept arrived on.
//!
//! Two parts of the pin are not here and neither belongs to this row.
//! `OnGridInstantMessage`'s delivery of a stored `GroupInvitation` to a local
//! root (738-748) is the hypergrid arrival, which
//! `ferroan_services::groups::hg` and `ferroan_region::hg_arrival` carry; and
//! the banned-invitee case's own row is
//! P5.27b, which the connector's ban list already answers. See
//! [docs/found/Q760.md](../../../docs/found/Q760.md).

use super::*;
use ferroan_client::SceneGroupInvitee;
use ferroan_scene::instant_message::OutboundMessage;
use ferroan_services::groups::{InviteInfo, omv_uuid_parsed};

/// `InstantMessageDialog.GroupInvitation`, the dialog `InviteGroup` (1443) builds
/// its message with. Measured by reflecting the pin's own `UtopiaSkye.OpenMetaverse`
/// 1.2.9 assembly (`OpenMetaverse` 1.2.0.0), whose `InstantMessageDialog` is
/// byte-based; the fixture's environment block records it beside the two dialogs
/// below and `MessageBox` 1.
pub const DIALOG_GROUP_INVITATION: u8 = 3;

/// `InstantMessageDialog.GroupInvitationAccept`, the dialog `OnInstantMessage`
/// (358, 378) accepts on. Measured with the same reflection.
pub const DIALOG_GROUP_INVITATION_ACCEPT: u8 = 35;

/// `InstantMessageDialog.GroupInvitationDecline`, the dialog the same test (358,
/// 415) declines on. Measured with the same reflection.
pub const DIALOG_GROUP_INVITATION_DECLINE: u8 = 36;

/// `InstantMessageDialog.MessageBox`, the dialog the added-member message (395)
/// carries. Measured with the same reflection.
pub const DIALOG_MESSAGE_BOX: u8 = 1;

/// `msg.binaryBucket = new byte[20];` (1449): twenty zero bytes, no group id and
/// no name in them, which is not what [`super::group_notices`] writes into a
/// notice's bucket and is the whole of the difference. `hg.rs`'s hypergrid
/// invite carries the same twenty zeros.
const INVITE_BUCKET: [u8; 20] = [0u8; 20];

/// `msg.fromAgentName = "Groups";` (393): the added-member message's sender, a
/// literal and not the agent's name.
const GROUPS_SENDER: &str = "Groups";

/// `msg.message = string.Format("You have been added to the group.");` (394).
const ADDED_TEXT: &str = "You have been added to the group.";

/// The alert text `SendAgentAlertMessage` raises when the add refused (385):
/// `"Unable to add you to the group: " + reason`, `modal` false.
fn unable_to_add(reason: &str) -> String {
    format!("Unable to add you to the group: {reason}")
}

/// `LLClientView.HandleInviteGroupRequest` (12247-12260) for one (349):
/// `GroupsModule.InviteGroup` (1408-1456) once per `InviteData` block, in the
/// packet's own order.
///
/// The circuit has already cut the block list at its own `MAX_GROUP_INVITES` and
/// refused an empty one, so the loop here always has at least one entry and the
/// pin's unbounded `foreach` (12253) is bounded only from outside. Each entry is
/// one group read, one invite store and at most one instant message, as 1415,
/// 1425 and 1428-1451 run.
///
/// **No membership or power test of Ferroan's own.** `InviteGroup` carries the
/// pin's own un-actioned `// Todo: Security check, probably also want to send
/// some kind of notification` at 1422, which the row names and which is left as
/// it is; the only tests are the service's three inside `AddAgentToGroupInvite`
/// (`GroupsService.cs` 555-589) — a banned invitee, an existing member, and a
/// requester without `Invite` or without the power to assign the role — and each
/// answers `false`, which stores no row and sends no message (1426).
///
/// `region_id` is the region the invite message names at 1448, threaded from the
/// dispatch because the frame's own `im_region_id` is not readable from a bridge.
pub(super) fn group_invite(
    groups: GroupsClient,
    names: Arc<dyn NameSource>,
    frame: Arc<TerrainFrame>,
    region_id: Uuid,
    agent: Uuid,
    group: Uuid,
    invitees: Vec<SceneGroupInvitee>,
) -> SceneAnswer {
    if !groups.registered() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    SceneAnswer::wait(async move {
        for invitee in invitees {
            invite_group(&groups, &names, &frame, region_id, agent, group, &invitee).await?;
        }
        Ok(SceneReply::Applied)
    })
}

/// `GroupsModule.InviteGroup` (1408-1456) for one invitee: the name (1412), the
/// region (1413), the group record (1415-1420), the stored invite (1425) and,
/// when one was stored, the message (1428-1451).
///
/// The answer is the pin's `bool`, which its caller discards; a group with no row
/// (1416-1419) and any of the service's three refusals (1426) both answer `false`
/// and send nothing, and a connector failure is a refusal the viewer cannot act
/// on, as the pin's uncaught exception leaving the handler is.
async fn invite_group(
    groups: &GroupsClient,
    names: &Arc<dyn NameSource>,
    frame: &Arc<TerrainFrame>,
    region_id: Uuid,
    agent: Uuid,
    group: Uuid,
    invitee: &SceneGroupInvitee,
) -> Result<bool, SceneRefused> {
    // 1412: `string agentName = m_UserManagement.GetUserName(agentID);`, which
    // `UserManagementModule.cs` 399-404 answers with the cached user's two names
    // joined by a space, and with `"UnknownUMM2 " + uuid` when there is none.
    let agent_name = match names.account(agent).await {
        Some(name) => format!("{} {}", name.first, name.last),
        None => format!("UnknownUMM2 {agent}"),
    };
    // 1413: `RegionInfo regionInfo = m_sceneList[0].RegionInfo;`. The region's
    // own, and the only field of it 1448 reads.
    // 1415-1420: `GetGroupRecord(agentID.ToString(), groupID, null)`, the null
    // name argument being what 1415 passes.
    let record = match groups.group_record(agent, group, None).await {
        Ok(record) => record,
        Err(error) => {
            tracing::error!("ferroan-region: group invite record lookup failed: {error}");
            return Err(SceneRefused);
        }
    };
    let Some(record) = record else {
        // 1416-1419: `[Groups]: No such group {0}` and `return false`. The pin
        // logs at debug; so does this.
        tracing::debug!("ferroan-region: no group record for group {group}");
        return Ok(false);
    };
    // 1422 is the pin's own `// Todo: Security check, probably also want to send
    // some kind of notification`, and the row leaves it as a comment. 1423's
    // `UUID InviteID = UUID.Random();` is the invite the circuit never sees: the
    // (349) carries no invite id, so the region's is the one the message at 1434
    // names and the viewer echoes back on the (254).
    let invite = Uuid::new_v4();
    // 1425: `AddAgentToGroupInvite(agentID.ToString(), InviteID, groupID,
    // roleID, invitedAgentID.ToString())`. The service's three refusals are
    // inside it and answer `false` without storing a row.
    let invited = match groups
        .add_agent_to_group_invite(
            agent,
            invite,
            group,
            invitee.role,
            &invitee.agent.to_string(),
        )
        .await
    {
        Ok(invited) => invited,
        Err(error) => {
            tracing::error!("ferroan-region: group invite store failed: {error}");
            return Err(SceneRefused);
        }
    };
    if !invited {
        // 1426: the ban list, an existing membership, or no `Invite` power or no
        // power to assign the role. No row and no message, as at the pin.
        return Ok(false);
    }
    // 1428-1451. The pin's `m_msgTransferModule != null` test has no counterpart
    // here; see the module header.
    let message = invitation_im(
        invite,
        group,
        invitee.agent,
        &agent_name,
        &record.group_name,
        region_id,
    );
    // `OutgoingInstantMessage(msg, invitedAgentID)` (1451) asks
    // `GetActiveRootClient(msgTo)` (1660) and sends to the root it finds.
    // The invitee is not necessarily on this region — 1466-1477 answers null for
    // an agent with no presence here — and the pin's second branch (1666-1673)
    // would hand the message to the transfer module; that branch is not
    // installed, so a recipient with no viewer takes no packet, which is what
    // the frame's send does.
    if let Err(error) = frame.send_instant_message(
        invitee.agent,
        Box::new(ferroan_scene::instant_message::viewer_message(&message)),
        None,
    ) {
        tracing::warn!("ferroan-region: group invite message post failed: {error}");
    }
    Ok(true)
}

/// `InviteGroup`'s message (1430-1449), field for field.
///
/// Two of its fields are the commented-out lines the pin left in place: 1436's
/// `// msg.fromAgentID = agentID.Guid;` under 1437's `msg.fromAgentID =
/// groupID.Guid;`, so the message comes from the group and not from the agent who
/// invited, and 1439's `//msg.timestamp = (uint)Util.UnixTimeSinceEpoch();` under
/// 1440's `msg.timestamp = 0;`, so the message carries no stamp at all and not
/// the second it was built.
fn invitation_im(
    invite: Uuid,
    group: Uuid,
    invitee: Uuid,
    agent_name: &str,
    group_name: &str,
    region_id: Uuid,
) -> OutboundMessage {
    OutboundMessage {
        from_agent_id: group,
        from_agent_name: agent_name.to_string(),
        to_agent_id: invitee,
        dialog: DIALOG_GROUP_INVITATION,
        from_group: true,
        // 1442: `"{0} has invited you to join a group called {1}. There is no
        // cost to join this group."`, the agent's name and the stored group's.
        message: format!(
            "{agent_name} has invited you to join a group called {group_name}. \
             There is no cost to join this group."
        ),
        // 1434: the session field is the invite id, and it is what the viewer
        // echoes back on the (254) at 361.
        im_session_id: invite,
        offline: 0,
        position: [0.0; 3],
        binary_bucket: INVITE_BUCKET.to_vec(),
        parent_estate_id: 0,
        region_id,
        timestamp: 0,
    }
}

/// One of the two group invitation dialogs on a (254):
/// `GroupsModule.OnInstantMessage`'s arm (358-421) for one invite the stored row
/// still names.
///
/// `dialog` is 35 or 36 and `invite` is the message's session field, which the
/// circuit read off `MessageBlock.ID` (`LLClientView.cs` 9142). The invitee is
/// **not** carried: 375 compares `im.fromAgentID` with the invitee the row names,
/// and `im.fromAgentID` is the (254)'s own `AgentData.AgentID` (9136), which the
/// circuit's `valid_packet_ids` already matched against this connection. So the
/// agent who sent the dialog is the only agent whose invite it can answer, and
/// one that names another's invite id finds no row of its own at 361 and returns
/// at 366.
///
/// A decline answers [`SceneReply::Applied`] and sends nothing, as 415-421 does.
/// An accept answers [`SceneReply::InviteResult`], whose two fields are the
/// pin's `if`/`else` at 378-411.
pub(super) fn group_invite_response(
    groups: GroupsClient,
    names: Arc<dyn NameSource>,
    frame: Arc<TerrainFrame>,
    agent: Uuid,
    dialog: u8,
    invite: Uuid,
) -> SceneAnswer {
    if !groups.registered() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    SceneAnswer::wait(async move {
        // 361: `GetAgentToGroupInvite(remoteAgentIDstr, inviteID)`. The
        // requesting agent is the one the circuit holds, and the service reads
        // the row by the invite id alone (591-605), so the two arguments are the
        // circuit's agent and the packet's session field.
        let info = match groups.agent_to_group_invite(agent, invite).await {
            Ok(info) => info,
            Err(error) => {
                tracing::error!("ferroan-region: group invite lookup failed: {error}");
                return Err(SceneRefused);
            }
        };
        let Some(info) = info else {
            // 363-367: an invite id no row names. The pin warns at debug and
            // returns, and the viewer gets nothing — no alert, no message.
            tracing::warn!(
                "ferroan-region: group invite {invite} has no stored row for agent {agent}"
            );
            return Ok(SceneReply::Applied);
        };
        // 371-375: the message must be the invitee's own. `invitee` is the row's
        // principal read through the six-argument `ParseUniversalUserIdentifier`,
        // and `fromAgentID` is this circuit's agent, so the test is whether the
        // row belongs to the agent who sent the dialog.
        if invitee_of(&info.agent_id) != Some(agent) {
            // 375's `if` has no `else`: a dialog carrying another agent's invite
            // id falls out of the arm and nothing happens.
            tracing::warn!(
                "ferroan-region: group invite {invite} belongs to another agent and was ignored"
            );
            return Ok(SceneReply::Applied);
        }
        if dialog == DIALOG_GROUP_INVITATION_DECLINE {
            return decline(&groups, &info, agent, invite).await;
        }
        // 378: the accept. The pin's two `if`s at 378 and 415 are independent
        // and the circuit posts this arm for 35 alone, so "not the decline" is
        // the accept; the assertion is the row's own contract and not a test of
        // anything a sender controls.
        debug_assert_eq!(dialog, DIALOG_GROUP_INVITATION_ACCEPT);
        accept(&groups, &names, &frame, agent, &info, invite).await
    })
}

/// `OnInstantMessage`'s accept arm (378-412): add the member, then either the
/// alert a refusal raises (385) or the message and the group data update the add
/// earns (386-409), then — always, and inside this branch alone — withdraw the
/// invite (411).
async fn accept(
    groups: &GroupsClient,
    names: &Arc<dyn NameSource>,
    frame: &Arc<TerrainFrame>,
    agent: Uuid,
    info: &InviteInfo,
    invite: Uuid,
) -> Result<SceneReply, SceneRefused> {
    // 384: `AddAgentToGroup(remoteAgentIDstr, invitee.ToString(),
    // inviteInfo.GroupID, inviteInfo.RoleID, string.Empty, out reason)`. The
    // access token is the empty string 384 passes, and `reason` is the service's
    // own refusal text. The service's invitation read at 511 makes `invited` true
    // when the role matches the stored invite (512), which skips the power test at
    // 524 — an invitee who was invited does not need `Invite`.
    let added = match groups
        .add_agent_to_group(agent, &agent.to_string(), info.group_id, info.role_id, "")
        .await
    {
        Ok(added) => added,
        Err(error) => {
            tracing::error!("ferroan-region: group invite accept failed: {error}");
            return Err(SceneRefused);
        }
    };
    let reply = if let (false, reason) = added {
        // 385: `SendAgentAlertMessage("Unable to add you to the group: " +
        // reason, false)`. `modal` is false, as the (135)'s second byte.
        SceneReply::InviteResult {
            update: None,
            alert: Some(unable_to_add(&reason)),
        }
    } else {
        // 388-403: the added-member message, then 404's group data update.
        let message = OutboundMessage {
            from_agent_id: Uuid::nil(),
            from_agent_name: GROUPS_SENDER.to_string(),
            to_agent_id: agent,
            dialog: DIALOG_MESSAGE_BOX,
            from_group: false,
            message: ADDED_TEXT.to_string(),
            // 389: the zero session id, which `LLClientView.SendInstantMessage`
            // (1196-1200) writes as `fromAgentID ^ toAgentID` — the zero id
            // XORed with the invitee's own.
            im_session_id: Uuid::nil(),
            offline: 0,
            position: [0.0; 3],
            // 401: `Array.Empty<byte>()`, and not the twenty zeros an invite
            // carries.
            binary_bucket: Vec::new(),
            parent_estate_id: 0,
            // 400: the zero region id, as a notice's message carries.
            region_id: Uuid::nil(),
            // 392: `(uint)Util.UnixTimeSinceEpoch()`, and the one field of the
            // two messages this row builds that is not zero.
            timestamp: unix_seconds(),
        };
        // 403: `OutgoingInstantMessage(msg, invitee)`. The invitee is this
        // circuit's agent — 375 has shown it — so 1660's
        // `GetActiveRootClient` finds the viewer and the local branch (1664) is
        // the one that runs.
        if let Err(error) = frame.send_instant_message(
            agent,
            Box::new(ferroan_scene::instant_message::viewer_message(&message)),
            None,
        ) {
            tracing::warn!("ferroan-region: group invite accept message post failed: {error}");
        }
        // 404-407: `GetActiveRootClient(invitee)` and, when it is not null,
        // `SendAgentGroupDataUpdate(inviteeClient, true)`. The null test cannot
        // fail here: the message above was just posted to this same agent, so a
        // presence is on this region.
        SceneReply::InviteResult {
            update: Some(
                super::group_bridge::agent_group_update(groups.clone(), names.clone(), agent)
                    .await?,
            ),
            alert: None,
        }
    };
    // 411: `RemoveAgentToGroupInvite(remoteAgentIDstr, inviteID)`, inside the
    // accept branch and after both of its legs, so an invite is withdrawn whether
    // the add took or not.
    if let Err(error) = groups.remove_agent_to_group_invite(agent, invite).await {
        tracing::error!("ferroan-region: group invite withdrawal failed: {error}");
        return Err(SceneRefused);
    }
    Ok(reply)
}

/// `OnInstantMessage`'s decline arm (415-421): withdraw the invite, then
/// `RemoveAgentFromGroup(remoteAgentIDstr, inviteInfo.AgentID,
/// inviteInfo.GroupID)`.
///
/// No viewer text, which is the row's own ("Decline clears the invite and shows
/// no viewer text"). The second call is the pin's and is not a no-op the row
/// authorises skipping: it names the invitee as the agent to remove and the
/// requesting agent as the one who removes, so an invitee who was already
/// added — a group the invite's role made them a member of, or one they joined
/// by open enrolment between the invite and the decline — is removed, and
/// anyone else's membership is untouched because the service's power test
/// (`GroupsService.cs` 537-553) refuses it.
async fn decline(
    groups: &GroupsClient,
    info: &InviteInfo,
    agent: Uuid,
    invite: Uuid,
) -> Result<SceneReply, SceneRefused> {
    if let Err(error) = groups.remove_agent_to_group_invite(agent, invite).await {
        tracing::error!("ferroan-region: group invite withdrawal failed: {error}");
        return Err(SceneRefused);
    }
    if let Err(error) = groups
        .remove_agent_from_group(agent, &info.agent_id, info.group_id)
        .await
    {
        tracing::error!("ferroan-region: group invite decline removal failed: {error}");
        return Err(SceneRefused);
    }
    Ok(SceneReply::Applied)
}

/// The avatar id the stored invite names, read off the text the store holds.
///
/// `OnInstantMessage` (374) runs the six-argument
/// `Util.ParseUniversalUserIdentifier` (`Util.cs` 3928-4009) over
/// `inviteInfo.AgentID` and keeps its `out uuid`. On both write paths that text
/// is the 36 characters a `UUID.ToString()` gives: `InviteGroup` (1425) stores
/// `invitedAgentID.ToString()`, and the hypergrid connector stores
/// `invited_agent_id.to_string()` (`crates/ferroan-services/src/groups/hg.rs`
/// 941-944). The six-argument form parses a text of 36 units whole (3932-3938),
/// so [`omv_uuid_parsed`] is that branch and all of it either path can reach;
/// `crates/ferroan-region/src/group_chat.rs`'s `member_avatar` is the whole form
/// ported, for the
/// member list, whose rows the connector maps through
/// `ForeignImporter.ConvertGroupMembersData` and which can hold a Hypergrid
/// principal. An invite row cannot, and `docs/found/Q760.md` records the
/// difference.
///
/// The three refusals that leave no uuid (3940-3947, 3949-3955, 3965-3972) all
/// leave `UUID.Zero`, and 375 compares that with an agent id the circuit has
/// already matched against a real connection, so they answer `None` here as
/// `Some(Uuid::nil())` would there: neither passes.
fn invitee_of(stored: &str) -> Option<Uuid> {
    omv_uuid_parsed(stored)
}

/// `(uint)Util.UnixTimeSinceEpoch()` (392), the added-member message's stamp.
/// The pin's helper is wall-clock seconds since the epoch as a `uint`; a clock
/// behind the epoch answers zero and one past 2106 saturates, neither of which
/// the pin's cast would notice and neither of which may panic here.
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

    /// One recorded case of `fixtures/group-notices/group-notices.txt`, read the
    /// way that file's own header says: a `case <id> <title>` line, then `in`
    /// and `out` lines of `key=value` pairs whose value runs to the end of the
    /// line. `group_notices.rs` carries the same reader in its own test module
    /// because that one is private to it; the two read one file, so a fixture
    /// change moves both.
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

        /// A recorded byte array: uppercase hex with no separator, and `-` for
        /// an empty or null one.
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
        fixture_value("rig ", key, "the fixture's rig block")
    }

    /// One value of the fixture's `env` block: a measurement taken off the
    /// pinned assembly rather than chosen, so a dialog a test compares against
    /// is the package's own number and not one typed here.
    fn env_value(key: &str) -> String {
        fixture_value("env ", key, "the fixture's environment block")
    }

    fn fixture_value(prefix: &str, key: &str, block: &str) -> String {
        let text = include_str!("../../../fixtures/group-notices/group-notices.txt");
        let mut found = text
            .lines()
            .filter_map(|line| line.strip_prefix(prefix))
            .filter_map(|body| body.split_once('='))
            .filter(|(name, _)| *name == key)
            .map(|(_, value)| value.to_owned());
        found
            .next()
            .unwrap_or_else(|| panic!("{block} has no {key}"))
    }

    /// The four dialogs this row names, each against the assembly measurement
    /// the fixture records for it. The region's arm compares the (254) against
    /// two of them and `InviteGroup` builds its message with a third, so a
    /// package move that changed any of the four moves these tests rather than
    /// passing quietly. The fixture's environment block names five more the
    /// notice paths read, which `group_notices.rs` compares against.
    #[test]
    fn the_four_dialogs_are_the_ones_the_pins_assembly_carries() {
        let recorded_dialog = |key: &str| -> u8 {
            u8::try_from(env_value(key).parse::<u32>().expect("a recorded dialog"))
                .expect("a recorded dialog fits a byte")
        };

        assert_eq!(
            DIALOG_GROUP_INVITATION,
            recorded_dialog("dialog_group_invitation")
        );
        assert_eq!(
            DIALOG_GROUP_INVITATION_ACCEPT,
            recorded_dialog("dialog_group_invitation_accept")
        );
        assert_eq!(
            DIALOG_GROUP_INVITATION_DECLINE,
            recorded_dialog("dialog_group_invitation_decline")
        );
        assert_eq!(DIALOG_MESSAGE_BOX, recorded_dialog("dialog_message_box"));

        // The invitation the (349) builds and the two dialogs that answer it are
        // three different numbers, and 14a and 14c record 35 and 36 on the wire,
        // so the arm cannot mistake an answer for the invitation it answers.
        assert_ne!(DIALOG_GROUP_INVITATION, DIALOG_GROUP_INVITATION_ACCEPT);
        assert_ne!(
            DIALOG_GROUP_INVITATION_ACCEPT,
            DIALOG_GROUP_INVITATION_DECLINE
        );
        assert_eq!(
            recorded("14a").number("dialog"),
            u32::from(DIALOG_GROUP_INVITATION_ACCEPT)
        );
        assert_eq!(
            recorded("14c").number("dialog"),
            u32::from(DIALOG_GROUP_INVITATION_DECLINE)
        );
    }

    /// Case 13a: `InviteGroup`'s message (1430-1449) for an invitee who is an
    /// active root, field for field against what the pin recorded.
    ///
    /// The invite id is the one `UUID.Random()` minted at 1423 and has no seed,
    /// so the fixture records the three relations that decide it — the stored
    /// row, the message's session field and the datagram all carry the *same*
    /// id, and that id is none of the group's, the inviter's or the invitee's —
    /// and never the id itself. This test hands [`invitation_im`] one and
    /// requires the message to carry it back into the session field; what
    /// decides the id the region stores and the datagram that carries it is the
    /// circuit test in `main.rs`.
    #[test]
    fn the_invite_message_is_the_one_the_pin_recorded() {
        let case = recorded("13a");
        let invite = Uuid::parse_str(&rig_value("chosen_invite")).expect("the rig's invite id");
        let group = case.id("group");
        let invitee = case.id("invitee");
        let inviter = case.id("inviter");
        let region = Uuid::parse_str(&rig_value("region")).expect("the rig's region");
        let agent_name = rig_value("inviter_name");
        let group_name = rig_value("group_name");

        let message = invitation_im(invite, group, invitee, &agent_name, &group_name, region);

        // 1437 sets the *group* as the sender, under 1436's commented-out agent
        // id, so the message does not come from the agent who invited.
        assert_eq!(message.from_agent_id, group, "1437");
        assert_ne!(message.from_agent_id, inviter, "1436 is commented out");
        assert!(case.flag("invite_from_agent_id_is_the_group"));
        assert_eq!(message.to_agent_id, invitee, "1431");
        assert!(case.flag("invite_to_agent_id_is_the_invitee"));
        assert_eq!(
            message.im_session_id, invite,
            "1434 puts the invite id in the session field"
        );
        assert!(case.flag("invite_im_session_id_is_the_minted_invite_id"));
        assert!(case.flag("invite_session_id_is_the_stored_invite_id"));
        assert!(case.flag("minted_invite_id_is_not_the_group"));
        assert!(case.flag("minted_invite_id_is_not_the_inviter"));
        assert!(case.flag("minted_invite_id_is_not_the_invitee"));
        assert_eq!(
            u64::from(message.dialog),
            u64::from(case.number("invite_dialog")),
            "1443"
        );
        assert_eq!(message.dialog, DIALOG_GROUP_INVITATION);
        assert_eq!(message.from_group, case.flag("invite_from_group"), "1444");
        assert_eq!(
            u64::from(message.offline),
            u64::from(case.number("invite_offline")),
            "1445"
        );
        assert_eq!(
            message.parent_estate_id,
            case.value("invite_parent_estate_id")
                .parse::<u32>()
                .expect("a recorded estate id"),
            "1446"
        );
        assert_eq!(message.position, [0.0, 0.0, 0.0], "1447");
        assert_eq!(case.value("invite_position"), "0,0,0");
        assert_eq!(
            message.region_id, region,
            "1448, read off the region's config"
        );
        assert_eq!(case.id("invite_region_id"), region);
        // 1440, under 1439's commented-out wall clock: the message carries no
        // stamp at all, which is what separates it from the added-member
        // message the accept builds at 392.
        assert_eq!(
            u64::from(message.timestamp),
            u64::from(case.number("invite_timestamp"))
        );
        assert_eq!(case.number("invite_timestamp"), 0);
        assert_eq!(
            message.from_agent_name,
            case.value("invite_from_agent_name"),
            "1441"
        );
        assert_eq!(message.from_agent_name, agent_name);
        assert_eq!(message.message, case.value("invite_message"), "1442");
        assert_eq!(
            message.message,
            format!(
                "{agent_name} has invited you to join a group called {group_name}. \
                 There is no cost to join this group."
            ),
            "the text at 1442 carries the inviter's name and the STORED group's"
        );
        assert!(case.flag("invite_message_carries_the_group_name"));
        assert!(case.flag("invite_message_carries_the_inviter_name"));
        // 1449: twenty zero bytes, no group id and no name in them.
        assert_eq!(message.binary_bucket, case.bytes("invite_binary_bucket"));
        assert_eq!(message.binary_bucket, INVITE_BUCKET.to_vec());
        assert_eq!(INVITE_BUCKET.len(), 20);
        assert_eq!(
            message.binary_bucket.len() as u32,
            case.number("invite_binary_bucket_length")
        );
        assert!(message.binary_bucket.iter().all(|byte| *byte == 0));
        assert_eq!(
            case.value("transfer_module_calls"),
            "-",
            "13a's invitee is an active root, so 1660-1664 delivered it locally"
        );
    }

    /// The added-member message's literals (392-401) against 14a's record. The
    /// message the accept builds is not the invitation's: it comes from no agent
    /// at all, carries no invite id, and does carry a stamp.
    #[test]
    fn the_added_members_message_literals_are_the_ones_the_pin_recorded() {
        let case = recorded("14a");

        assert_eq!(GROUPS_SENDER, case.value("accept_from_agent_name"), "397");
        assert!(case.flag("accept_from_agent_name_is_groups"));
        assert_eq!(ADDED_TEXT, case.value("accept_message"), "398");
        assert!(case.flag("accept_message_is_the_literal"));
        assert_eq!(
            u32::from(DIALOG_MESSAGE_BOX),
            case.number("accept_dialog"),
            "393"
        );
        assert!(case.flag("accept_dialog_is_message_box"));
        assert!(!case.flag("accept_from_group"), "396");
        // 394 and 399 leave both identifiers at zero, and 400 leaves the estate
        // and the region at zero too.
        assert_eq!(case.id("accept_from_agent_id"), Uuid::nil());
        assert!(case.flag("accept_from_agent_id_is_zero"));
        assert_eq!(case.id("accept_im_session_id"), Uuid::nil());
        assert!(case.flag("accept_session_id_is_zero"));
        assert_eq!(case.id("accept_region_id"), Uuid::nil());
        assert!(case.flag("accept_region_id_is_zero"));
        assert_eq!(case.value("accept_position"), "0,0,0");
        assert_eq!(case.number("accept_offline"), 0, "395");
        assert!(
            case.bytes("accept_binary_bucket").is_empty(),
            "the pin leaves it null"
        );
        assert_eq!(case.number("accept_binary_bucket_length"), 0);
        assert!(case.flag("accept_binary_bucket_is_empty"));
        // The one field that is not a literal: 392's wall clock, which the
        // fixture refuses to name and records only as not zero.
        assert_eq!(case.value("accept_timestamp"), "(not recorded)");
        assert!(case.flag("timestamp_is_not_zero"));
        assert!(unix_seconds() > 0, "(uint)Util.UnixTimeSinceEpoch() at 392");
    }

    /// Case 14b: 385's concatenation of the fixed half and the reason the
    /// service's `AddAgentToGroup` gave. The rig stands in for the service, so
    /// the reason is an input and what this decides is the text the module
    /// raises; the fixture names the reason it fed the pin on its own line and
    /// the two agree because the pin's failure text is that literal.
    #[test]
    fn the_refused_accept_raises_the_alert_the_pin_raises() {
        let case = recorded("14b");
        let reason = case.value("add_agent_to_group_reason");
        assert!(!reason.is_empty(), "the fixture feeds a reason");
        assert_eq!(
            unable_to_add(reason),
            case.value("alert_literal"),
            "385's fixed half is 'Unable to add you to the group: '"
        );
        assert!(!case.flag("alert_modal"), "385's second argument is false");
        assert_eq!(case.number("alerts"), 1);
        // A refusal sends the added-member message nowhere: 386-403 is the else
        // of 384's test, and 411's withdrawal is outside both.
        assert_eq!(case.value("local_messages"), "0");
        assert_eq!(case.value("transfer_module_calls"), "-");
        assert_ne!(
            case.value("member_adds"),
            "-",
            "the add was attempted and refused, not skipped"
        );
    }

    /// 374's parse of the avatar id the stored row names, and the two refusals
    /// around it. Both write paths store the 36 characters a `UUID.ToString()`
    /// gives, so `Util.ParseUniversalUserIdentifier` parses the text whole, and
    /// 375 then compares it with the sender's own id — which is what 14e's
    /// record witnesses: the text parses, and it is not the sender's, so nothing
    /// is written.
    #[test]
    fn an_invite_rows_agent_text_is_read_back_as_the_invitee() {
        let case = recorded("14a");
        assert_eq!(
            invitee_of(case.value("accept_to_agent_id")),
            Some(case.id("invitee"))
        );

        let another = recorded("14e");
        assert_eq!(
            invitee_of(another.value("stored_row_agent_id")),
            Some(another.id("row_invitee"))
        );
        assert_ne!(
            invitee_of(another.value("stored_row_agent_id")),
            Some(another.id("sender")),
            "375 compares the row's agent with the sender, and 14e's pair differ"
        );
        assert_eq!(
            another.value("member_adds"),
            "-",
            "a refused accept writes nothing"
        );
        assert_eq!(another.value("alerts"), "0");
        assert_eq!(another.value("invite_withdrawals"), "-");

        // The shapes 374 must refuse. The zero id is the one that parses and is
        // not a refusal, which is why the store keeps a strict reader of its own.
        assert_eq!(invitee_of(""), None);
        assert_eq!(invitee_of("not an identifier"), None);
        assert_eq!(invitee_of(&Uuid::nil().to_string()), Some(Uuid::nil()));

        // 14d names an invite id no row carries: 372 answers nothing and the arm
        // leaves, so neither the add nor the withdrawal is reached.
        let unknown = recorded("14d");
        assert_eq!(unknown.value("connector_calls"), "GetAgentToGroupInvite");
        assert_eq!(unknown.value("member_adds"), "-");
        assert_eq!(unknown.value("invite_withdrawals"), "-");
    }
}
