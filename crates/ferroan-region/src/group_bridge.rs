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
//   Addons/OpenSim.Addons.Groups/GroupsModule.cs
//   Addons/OpenSim.Addons.Groups/Service/GroupsService.cs
//   Addons/OpenSim.Addons.Groups/Local/GroupsServiceLocalConnectorModule.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   Source/OpenSim.Region.ClientStack.LindenCaps/BunchOfCaps/BunchOfCaps.cs
//   Source/OpenSim.Framework/GroupData.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The groups bridge: the ten group requests the circuit posts — the (368)
//! activate, the (237) names, the (366) members, the (371) role data, the (373)
//! role members, the (351) profile, the (375) titles and Q759's three writes,
//! the (339) create, the (341) update and the (370) accept-notices flags — each
//! one answered from the group connector and not from the frame, as `GroupsModule`
//! answers them (`Addons/OpenSim.Addons.Groups/GroupsModule.cs` 323, 788-799,
//! 804-826, 828-845, 866-873, 875-889, 891-924, 949-958, 960-966 and 968-1022 at
//! Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), and the read Q451's review
//! added: the active group an arriving viewer's presence is named with, which the
//! pin's `ScenePresence` constructor takes from the same connector
//! (`ScenePresence.cs` 1253 over `LLClientView.RefreshGroupMembership`
//! 13198-13239) and this crate can only read here.
//!
//! Q758 (row P5.24a) moved these out of the region binary's `main.rs` and edited
//! no body, so a feature that adds one of them lands here and not in `main.rs`,
//! and a merge that changes one of them lands here too — the same rule
//! [`super::circuit_dispatch`] states for the dispatch and the same reason
//! [docs/found/Q795.md](../../../docs/found/Q795.md) gives for splitting the
//! region binary's hot files: one area per file, so two open pull requests
//! editing the same feature conflict in the feature and not in the file.
//! [`super::agent_data_update`], the (386) `AgentDataUpdate` builder Q745
//! landed, stays in `main.rs` until Q795c or Q795d takes it; the activate below
//! builds the same 387 from the same two reads and adds the title and the rows
//! the pin's `SendAgentGroupDataUpdate` sends after it (1529-1556).
//!
//! Every item is `pub(super)`, which is the visibility a private item of the
//! crate root had before the move: the whole binary, and no one outside it. The
//! call sites are the `if let` arms in `dispatch_circuits`'s login-scene closure
//! and the alternatives of the one `Missing` arm in `scene_call_with_address`,
//! which route every request this file answers, and one more call site is that
//! closure's `SceneCall::Arrive` seat, which reads [`arrival_active_group`] off
//! its own thread and rides the group into the arrival post instead of answering
//! one.

use super::*;
use ferroan_client::{
    CreateWriteSlots, GROUP_ANSWER_PARTS, SceneGroupMember, SceneGroupMembership,
    SceneGroupProfile, SceneGroupReply, SceneGroupRole, SceneGroupRoleMember, SceneGroupSettings,
    SceneGroupTitle, SceneGroupUpdate, SceneResult, WriteHold, WriteHoldRelease,
};
use ferroan_region::groups::member_agent_id;

/// `GroupsModule.ActivateGroup` (788-799) for one (368): the choice stored
/// through `SetAgentActiveGroup`, then `SendAgentGroupDataUpdate(remoteClient,
/// true)` (1529-1556), which is `SendDataUpdate` (1608-1650) — the same 387 the
/// request above builds, from the same two reads — and then the membership rows
/// `GetProfileListedGroupMemberships` (1564-1605) answers.
///
/// The requester is the agent itself on both reads, so the membership filter at
/// 1580-1588 never runs and every row passes (1589-1592). `title` is the
/// `activeGroupTitle` `SendDataUpdate` hands `SendScenePresenceUpdate` (1644),
/// and the circuit posts it to the frame between the two packets.
///
/// A refusal to store is not a refusal to answer. `SetAgentActiveGroup`
/// (`GroupsService.cs` 729-743) leaves a non-member's choice alone and answers
/// no value, `ActivateGroup` ignores that and sends the data anyway (792-798),
/// and the read-back therefore shows the group the agent was already in; the
/// zero id is stored without the membership test and so clears the title. Both
/// are why this path reads the active membership back rather than trusting the
/// id it was given.
///
/// Divergence: the pin's (386) handler answers `SendAgentGroupDataUpdate(…,
/// false)` too (`GroupsModule.cs` 316), so its membership rows go out as well.
/// Ferroan's 386 answers the 387 alone; `docs/found/Q758.md` records it.
pub(super) fn group_activate(
    groups: GroupsClient,
    names: Arc<dyn NameSource>,
    agent: Uuid,
    group: Uuid,
) -> SceneAnswer {
    if !groups.registered() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    SceneAnswer::wait(async move {
        let chosen = agent.to_string();
        if let Err(error) = groups.set_agent_active_group(agent, &chosen, group).await {
            tracing::error!("ferroan-region: active group choice failed: {error}");
            return Err(SceneRefused);
        }
        Ok(SceneReply::GroupUpdate(
            agent_group_update(groups, names, agent).await?,
        ))
    })
}

/// `GroupsModule.SendAgentGroupDataUpdate` (1529-1556): `SendDataUpdate`
/// (1608-1650) — the 387 built from the agent's active membership and its name —
/// and then the membership rows `GetProfileListedGroupMemberships` (1564-1605)
/// answers. Both the (368) above and a create that took (1013) end here, so the
/// two bridges call this rather than each building the same 387 from the same
/// two reads.
///
/// The requester is the agent itself on both reads, so the membership filter at
/// 1580-1588 never runs and every row passes (1589-1592). `title` is the
/// `activeGroupTitle` `SendDataUpdate` hands `SendScenePresenceUpdate` (1644),
/// and the circuit posts it to the frame between the two packets.
///
/// Q759's second FIX took the two reads apart into [`agent_group_data`] and
/// [`agent_group_rows`] and left this as their composition, because a create
/// that took answers in parts and needs the 387 and the title on their own —
/// 1550 runs before 1552, and the pin has no `try`/`catch` around either, so a
/// throw at 1550 prevents 1552 and not the reverse. The (368) still wants all
/// three at once and still gets them from here.
pub(super) async fn agent_group_update(
    groups: GroupsClient,
    names: Arc<dyn NameSource>,
    agent: Uuid,
) -> Result<SceneGroupUpdate, SceneRefused> {
    let (agent_data, title) = agent_group_data(groups.clone(), names, agent).await?;
    Ok(SceneGroupUpdate {
        agent_data,
        title,
        memberships: agent_group_rows(groups, agent).await?,
    })
}

/// `SendDataUpdate` (1608-1650) on its own: the agent's active membership
/// (1618-1624), its name (1627, with the `Unknown`/`Unknown` fallback at
/// 1634-1638), and the 387 and the title those two answers build (1640-1649).
///
/// This is the first of the two reads `SendAgentGroupDataUpdate` makes, and
/// nothing of the second depends on it: the rows at 1552 are a separate query
/// over the same agent. Splitting them is what lets a create that took send the
/// 387 before the rows are read, and what keeps a failure of the rows from
/// taking the 387 with it.
async fn agent_group_data(
    groups: GroupsClient,
    names: Arc<dyn NameSource>,
    agent: Uuid,
) -> Result<(SceneAgentData, String), SceneRefused> {
    let membership = match groups.active_membership(agent).await {
        Ok(membership) => membership,
        Err(error) => {
            tracing::error!("ferroan-region: active group membership lookup failed: {error}");
            return Err(SceneRefused);
        }
    };
    let name = names
        .account(agent)
        .await
        .unwrap_or_else(|| UserName::new("Unknown", "Unknown"));
    let (active_group_id, group_name, group_title, group_powers) = membership
        .map_or((Uuid::nil(), String::new(), String::new(), 0), |m| {
            (m.group_id, m.group_name, m.group_title, m.group_powers)
        });
    Ok((
        SceneAgentData {
            first_name: name.first,
            last_name: name.last,
            group_title: group_title.clone(),
            group_name,
            active_group_id,
            group_powers,
        },
        group_title,
    ))
}

/// `GetProfileListedGroupMemberships` (1564-1605), read at 1552 and sent by
/// `SendAgentGroupDataUpdate` at 1555: the agent's rows, every one of them
/// passing because the requester is the agent itself and the filter at
/// 1580-1588 never runs.
///
/// The second of the two reads, and the one Q759's second FIX left for last:
/// a failure here costs the rows and nothing already sent.
async fn agent_group_rows(
    groups: GroupsClient,
    agent: Uuid,
) -> Result<Vec<SceneGroupMembership>, SceneRefused> {
    let rows = match groups.agent_group_memberships(agent, agent).await {
        Ok(rows) => rows,
        Err(error) => {
            tracing::error!("ferroan-region: group membership rows lookup failed: {error}");
            return Err(SceneRefused);
        }
    };
    Ok(rows
        .into_iter()
        .map(|row| SceneGroupMembership {
            group_id: row.group_id,
            group_name: row.group_name,
            group_powers: row.group_powers,
            accept_notices: row.accept_notices,
            // `GroupInsigniaID = data[i].GroupPicture` (4238).
            group_insignia_id: row.group_picture,
            contribution: row.contribution,
            list_in_profile: row.list_in_profile,
            // The (173) `AvatarGroupsReply` event's `GroupTitle`
            // (`LLClientView.cs` 4198), which the 389 and the
            // `AgentGroupDataUpdate` event both leave out.
            group_title: row.group_title,
        })
        .collect())
}

/// The group the pin's presence constructor names, read here and carried into
/// the arrival post — Q451's review FIX A.
///
/// `ScenePresence`'s constructor ends with `RefreshGroupMembership()`
/// (`Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs` 1253, the last
/// statement in it), so a presence exists with the client view's active group
/// already named: `RefreshGroupMembership`
/// (`Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs` 13198-13239)
/// reads the module's `GetActiveMembershipData`
/// (`Addons/OpenSim.Addons.Groups/GroupsModule.cs` 943-947) and, when the agent
/// holds an active group that is among its memberships, takes that group's id
/// (13225); with no active membership it zeroes the id, the name and the powers
/// (13234-13236). The scene graph publishes the presence only after that
/// constructor has run (`Source/OpenSim.Region.Framework/Scenes/SceneGraph.cs`
/// 719-745, `m_scenePresenceMap[id] = presence` at 743), so no script can reach
/// a presence whose group is unread. Q451's review: a flags-zero transfer reads
/// that field (`Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 3981) and writes it
/// to every part (`Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs`
/// 3928), and Ferroan's presence starts at the zero id
/// (`crates/ferroan-scene/src/frame/inbound.rs` 1670) and took its group only
/// from a 387 (`crates/ferroan-client/src/circuit.rs` 3355-3358), so a viewer
/// who deeds an object before the first 387 named one deeds it to no group at
/// all.
///
/// **The order is the fix.** This row first landed the read as a post *behind*
/// the arrival's answer, and the review found the window that leaves: the frame
/// had already seated the presence, announced it and answered, so a script on
/// the script thread could pass `llTransferOwnership`'s presence gate
/// (`LSLSystemAPI.cs` 10625-10626) and deed the object with the nil the presence
/// starts at, and the late write then landed on an object already deeded. The
/// read therefore happens *before* the post, on this thread and not the frame's
/// — the frame does no I/O (D6) and the connector lives in this crate — and the
/// group rides into `Request::Arrive` through
/// [`TerrainFrame::arrive_with_active_group`], the one frame operation that seats
/// the presence, announces it and answers. The circuit still awaits the seat's
/// answer before it sends the arrival packet (`send_arrival` awaits
/// `login_position`), so the viewer cannot act on it either. What the order costs
/// is the cancelled answer: a circuit that goes away while the read is in flight
/// drops the answer's future before the post, so no presence is seated at all —
/// the pin's shape, where the constructor has not finished and `AddNewAgent` has
/// nothing to publish, and not the post-first shape's, under which the presence
/// stayed seated for a viewer that had left.
///
/// With the module off nothing is named, as the pin's `m_GroupsModule != null`
/// (13203) leaves the field at the zero id. A failed lookup logs and names
/// nothing, and the arrival still posts: the pin lets the exception reach
/// `Scene.AddNewAgent` (`Source/OpenSim.Region.Framework/Scenes/Scene.cs` 3382) and
/// the viewer never arrives, and this path keeps the softer answer because a
/// groups service that is down would otherwise take every arrival in the region
/// with it; `docs/found/Q451.md` records the divergence.
///
/// An agent with no active membership is left alone rather than zeroed. The
/// pin's constructor runs where `AddNewAgent` creates a presence —
/// `GetScenePresence` first and `CreateAndAddChildScenePresence` only when it
/// answers null (`Source/OpenSim.Region.Framework/Scenes/Scene.cs` 3430-3436) —
/// so its zeroing branch clears a field that is already zero, while Ferroan's
/// arrival seat reuses the presence it already holds (`Request::Arrive`'s
/// `or_insert_with`, `crates/ferroan-scene/src/frame.rs`), where a zero would
/// clear a group a (368) named after the last arrival.
pub(super) async fn arrival_active_group(groups: GroupsClient, agent: Uuid) -> Option<Uuid> {
    if !groups.registered() {
        return None;
    }
    match groups.active_membership(agent).await {
        Ok(Some(membership)) => Some(membership.group_id),
        Ok(None) => None,
        Err(error) => {
            tracing::error!("ferroan-region: arrival group membership lookup failed: {error}");
            None
        }
    }
}

/// `GroupsModule.HandleUUIDGroupNameRequest` (323-340), once per block the (237)
/// request carries: the group's record through `GetGroupRecord`, whose name
/// answers when a row exists and `Unknown` when none does (329-337), and then
/// `SendGroupNameReply` (3595-3610), which the circuit queues one per pair. A
/// zero id answers `Unknown` too, as the pin's does — the local connector tests
/// the id first and answers null for a zero id with a null name
/// (`GroupsServiceLocalConnectorModule.cs` 160-168).
///
/// The name argument is null on this path (329) and not the empty string the
/// profile passes (898); the two connectors read that difference one statement
/// and neither finds a row by it (`groups.rs`'s `group_record`).
///
/// Divergence, narrower than it was: the pin's `HandleUUIDGroupNameRequest`
/// (`LLClientView.cs` 8967-8981) drops the whole request when the client's
/// presence is null, deleted, or in transit and not in local transit. The frame
/// carries the two crossing words now (Q762 gave them to it for the
/// `GroupMemberData` cap, `BunchOfCaps.cs` 2188-2189), but this bridge takes no
/// frame and still answers a seated viewer's names whatever the crossing state;
/// `docs/found/Q758.md` records the divergence and `docs/found/Q762.md` records
/// that the words it needs are now on the frame.
pub(super) fn group_names(groups: GroupsClient, agent: Uuid, ids: Vec<Uuid>) -> SceneAnswer {
    if !groups.registered() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    SceneAnswer::wait(async move {
        let mut names = Vec::with_capacity(ids.len());
        for id in ids {
            let record = match groups.group_record(agent, id, None).await {
                Ok(record) => record,
                Err(error) => {
                    tracing::error!("ferroan-region: group name lookup failed: {error}");
                    return Err(SceneRefused);
                }
            };
            names.push((
                id,
                record.map_or_else(|| "Unknown".to_string(), |record| record.group_name),
            ));
        }
        Ok(SceneReply::GroupNames(names))
    })
}

/// `GroupsModule.GroupMembersRequest` (828-845) for one (366): the whole member
/// list of the group the request names, each row's principal narrowed as
/// [`member_agent_id`] narrows it. The module passes
/// `GetRequestingAgentIDStr(remoteClient)` (834, 1697-1700) — the agent's own id
/// as text — and the request's group id, and tests **no permission of any
/// kind**: no membership, no power, no god gate, and not even that the group
/// exists. `LLClientView.HandleGroupMembersRequest` (11941-11985) tests none
/// either, so any viewer with a circuit may ask for any group's member list; the
/// only filter is the service's own visibility rule (326-330), which answers
/// inside [`GroupsClient::group_members`]. `docs/found/Q762.md` records it.
///
/// The list leaves whole, not in blocks: the pin reads `members.Count` once at
/// 11950 before its loop and writes that total into every (367)'s
/// `GroupData.MemberCount` (11967), so a block count the bridge does not know yet
/// cannot change what the first block says. The blocks of 25 are the circuit's
/// (11954-11956) and [`SceneReply::GroupMembers`] is empty for a group with no
/// members, which sends no packet at all (11952).
pub(super) fn group_members(groups: GroupsClient, agent: Uuid, group: Uuid) -> SceneAnswer {
    if !groups.registered() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    SceneAnswer::wait(async move {
        let rows = match groups.group_members(agent, group).await {
            Ok(rows) => rows,
            Err(error) => {
                tracing::error!("ferroan-region: group member list lookup failed: {error}");
                return Err(SceneRefused);
            }
        };
        Ok(SceneReply::GroupMembers(
            rows.into_iter()
                .map(|row| SceneGroupMember {
                    agent_id: member_agent_id(&row.agent_id),
                    contribution: row.contribution,
                    online_status: row.online_status,
                    agent_powers: row.agent_powers,
                    title: row.title,
                    is_owner: row.is_owner,
                })
                .collect(),
        ))
    })
}

/// `GroupsModule.GroupRoleDataRequest` (866-873) for one (371): every role of
/// the group, each row as the service read it. The module passes
/// `GetRequestingAgentIDStr(remoteClient)` (870, 1697-1700) — the agent's own id
/// as text — and the request's group id, and reads nothing of either beyond
/// passing them on: `LLClientView.HandleGroupRoleDataRequest` (11987-12022)
/// takes the packet's one group id, and the service call under the module is one
/// delegation over `_GetGroupRoles`
/// (`Addons/OpenSim.Addons.Groups/Service/GroupsService.cs` 466-470, 1074-1097)
/// that carries no further argument into the read. The answer is therefore the
/// group's whole role list whatever asked, which is the pin's shape and the one
/// this bridge reproduces.
///
/// The list leaves whole and not in blocks: the pin builds one (372) with
/// `RoleCount = titles.Count` (12003) and one block per role (12004-12019), so
/// there is no count the circuit cannot hold when it starts and nothing to cut.
/// A group with no roles answers the empty list, which still sends one packet
/// with `RoleCount` zero; a region with no groups module answers
/// [`SceneReply::Missing`] and sends nothing, as 11989-11990 does.
///
/// Neither text field is narrowed here. `Name` and `Description` go to the
/// circuit at their stored width and the circuit cuts them with the pin's own
/// `Util.StringToBytes256` and `StringToBytes1024` (12012, 12014); `Title`'s null
/// test at 12013 and the empty text reach the same bytes, which is why
/// [`SceneGroupRole`] carries a `String` and not an `Option`.
pub(super) fn group_role_data(groups: GroupsClient, agent: Uuid, group: Uuid) -> SceneAnswer {
    if !groups.registered() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    SceneAnswer::wait(async move {
        let roles = match groups.group_roles(agent, group).await {
            Ok(roles) => roles,
            Err(error) => {
                tracing::error!("ferroan-region: group role data lookup failed: {error}");
                return Err(SceneRefused);
            }
        };
        Ok(SceneReply::GroupRoles(
            roles
                .into_iter()
                .map(|role| SceneGroupRole {
                    role_id: role.role_id,
                    name: role.name,
                    title: role.title,
                    description: role.description,
                    powers: role.powers,
                    members: role.members,
                })
                .collect(),
        ))
    })
}

/// `GroupsModule.GroupRoleMembersRequest` (875-889) for one (373): every
/// (role, member) pair of the group, each member's principal narrowed as
/// [`member_agent_id`] narrows it. The module passes the requester's own id as
/// text (879, 1697-1700) and the request's group id, and the service call under
/// it does narrow the list by that membership (`GetGroupRoleMembers`,
/// `GroupsService.cs` 472-482, the `MemberVisible` cut at 1111-1112 inside
/// `_GetGroupRoleMembers` 1099-1136): a requester who is not a member reads only
/// the members of a role whose powers carry `GroupPowers.MemberVisible`, and a
/// group with no roles answers no rows at all. Both connectors apply that
/// narrowing and both narrow
/// every row's principal through
/// `ForeignImporter.ConvertGroupRoleMembersData`
/// (`Addons/OpenSim.Addons.Groups/ForeignImporter.cs` 59-70), so the uuid this
/// bridge answers is the one the pin's packet would carry.
///
/// The list leaves whole and not in blocks of 32: the pin reads the count once at
/// 12034 before its loop and writes it into every (374)'s `TotalPairs` (12049),
/// so a cut made here would have to carry the total beside every packet anyway.
/// An empty list answers an empty list, which sends no packet at all because
/// 12036's `while` never runs; a region with no groups module answers
/// [`SceneReply::Missing`] and sends nothing, as 12026-12027 does.
pub(super) fn group_role_members(groups: GroupsClient, agent: Uuid, group: Uuid) -> SceneAnswer {
    if !groups.registered() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    SceneAnswer::wait(async move {
        let rows = match groups.group_role_members(agent, group).await {
            Ok(rows) => rows,
            Err(error) => {
                tracing::error!("ferroan-region: group role member lookup failed: {error}");
                return Err(SceneRefused);
            }
        };
        Ok(SceneReply::GroupRoleMembers(
            rows.into_iter()
                .map(|row| SceneGroupRoleMember {
                    role_id: row.role_id,
                    member_id: member_agent_id(&row.member_id),
                })
                .collect(),
        ))
    })
}

/// `GroupsModule.GroupTitlesRequest` (804-826) for one (375): the roles the
/// agent holds in the group (808) and its membership row (809), then one title
/// per role in the service's own order. `Selected` is the membership's active
/// role compared with the role's id (815-820), and false when the agent holds no
/// row at all — the pin leaves the field at its default inside that branch.
///
/// The reply goes out whatever the list holds: `HandleGroupTitlesRequest`
/// (11846-11876) builds a block per title and sends, so a group the agent does
/// not belong to — or a zero id, whose role list is empty — answers an empty
/// (376) rather than nothing. Neither the zero id nor a repeat is suppressed
/// here; the (375) has no quiet window, which is the (351)'s alone.
pub(super) fn group_titles(groups: GroupsClient, agent: Uuid, group: Uuid) -> SceneAnswer {
    if !groups.registered() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    SceneAnswer::wait(async move {
        let agent_id = agent.to_string();
        let roles = match groups.agent_group_roles(agent, &agent_id, group).await {
            Ok(roles) => roles,
            Err(error) => {
                tracing::error!("ferroan-region: group role lookup failed: {error}");
                return Err(SceneRefused);
            }
        };
        let membership = match groups.group_membership(agent, &agent_id, group).await {
            Ok(membership) => membership,
            Err(error) => {
                tracing::error!("ferroan-region: group membership lookup failed: {error}");
                return Err(SceneRefused);
            }
        };
        let selected = membership.map(|membership| membership.active_role);
        Ok(SceneReply::GroupTitles(
            roles
                .into_iter()
                .map(|role| SceneGroupTitle {
                    // `title.Name = role.Name` (815): the role's `Name` column,
                    // "Everyone" and not its `Title` "Member", which is what the
                    // (376) block carries and what a viewer lists.
                    title: role.name,
                    role_id: role.role_id,
                    selected: selected.is_some_and(|active| active == role.role_id),
                })
                .collect(),
        ))
    })
}

/// `GroupsModule.GroupProfileRequest` (891-924) for one (351): the group record
/// for the fourteen fields the group owns and the membership row for the two the
/// member owns, `MemberTitle` and `PowersMask` left at their defaults when the
/// agent holds no row (917-921), and `Money` zero either way: the pin writes
/// `profile.Money = 0;` at 911 inside the row-exists block, and the struct
/// `GroupProfileData` leaves its `Money` field (`GroupData.cs` 91) at zero when
/// there is no row to read.
///
/// Laid over that is the god override `LLClientView.HandleGroupProfileRequest`
/// (11923-11933) puts on the reply: an administrator who is not a member of the
/// group, whose viewer carries god mode, reads `OpenEnrollment` true and
/// `MembershipFee` zero. `Permissions.IsGod` (`Scene.Permissions.cs` 883-895)
/// is the permissions module's handler, [`StaffGate::is_administrator`], and
/// `IsGroupMember` (421) is the client's membership cache, which Ferroan reads
/// from the service instead — the same rows the cache is filled from, since the
/// fill walks the agent's own unfiltered list (1589-1592).
///
/// A group with no row answers [`SceneReply::Missing`], which posts nothing:
/// that is the pin's `d.GroupID.IsZero()` test (11903-11904) reached from the
/// other side, and it is also what the module-off case answers, so the circuit
/// needs no third answer. The ten-second suppression is the circuit's, read and
/// written before this bridge is posted (11888-11893).
pub(super) fn group_profile(
    groups: GroupsClient,
    staff: StaffGate,
    frame: Arc<ferroan_scene::TerrainFrame>,
    agent: Uuid,
    group: Uuid,
) -> SceneAnswer {
    if !groups.registered() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    SceneAnswer::wait(async move {
        let agent_id = agent.to_string();
        let record = match groups.group_record(agent, group, Some("")).await {
            Ok(record) => record,
            Err(error) => {
                tracing::error!("ferroan-region: group profile lookup failed: {error}");
                return Err(SceneRefused);
            }
        };
        let Some(record) = record else {
            return Ok(SceneReply::Missing);
        };
        let membership = match groups.group_membership(agent, &agent_id, group).await {
            Ok(membership) => membership,
            Err(error) => {
                tracing::error!("ferroan-region: group membership lookup failed: {error}");
                return Err(SceneRefused);
            }
        };
        let god = staff.is_administrator(agent) && !is_member(&groups, agent, group).await?;
        // Q858 FIX 4: read the live viewer god flag from the frame's mirror, not
        // the settings-based rule. The pin reads `p.IsViewerUIGod` at the time
        // of the profile request, which is the controller's current level, not
        // the initial one. A grid god who has turned god mode off reads it false
        // and gets the stored values.
        let viewer_god = frame
            .live_god_flags()
            .get(agent)
            .is_some_and(|(_, viewer_god)| viewer_god);
        let override_god = god && viewer_god;
        Ok(SceneReply::GroupProfile(SceneGroupProfile {
            group_id: record.group_id,
            name: record.group_name,
            charter: record.charter,
            show_in_list: record.show_in_list,
            member_title: membership
                .as_ref()
                .map_or_else(String::new, |m| m.group_title.clone()),
            powers_mask: membership.map_or(0, |m| m.group_powers),
            insignia_id: record.group_picture,
            founder_id: record.founder_id,
            membership_fee: if override_god {
                0
            } else {
                record.membership_fee
            },
            open_enrollment: record.open_enrollment || override_god,
            // `profile.Money = 0;` (911): the pin writes it inside the
            // row-exists block, and `GroupProfileData`'s `Money` field defaults
            // to zero anyway, so the (352) block carries a zero either way.
            money: 0,
            membership_count: record.member_count,
            roles_count: record.role_count,
            allow_publish: record.allow_publish,
            mature_publish: record.mature_publish,
            owner_role: record.owner_role_id,
        }))
    })
}

/// `LLClientView.IsGroupMember` (421), read from the service rather than the
/// client's cache. A failed lookup refuses the whole profile rather than
/// answering the override on a membership it could not read.
async fn is_member(groups: &GroupsClient, agent: Uuid, group: Uuid) -> Result<bool, SceneRefused> {
    match groups.memberships(agent).await {
        Ok(memberships) => Ok(memberships.contains_key(&group)),
        Err(error) => {
            tracing::error!("ferroan-region: group membership list lookup failed: {error}");
            Err(SceneRefused)
        }
    }
}

/// `GroupsModule.CreateGroup` (968-1022) for one (339): the duplicate-name test,
/// the create-level test, the money gate, the service call, and then the (340)
/// `SendCreateGroupReply` (`LLClientView.cs` 4469-4481) builds — with
/// `SendAgentGroupDataUpdate` (1529-1556) after it when the create took, which
/// is the 387, title and rows [`agent_group_update`] answers with.
///
/// The refusals answer in the pin's order and with the pin's text, each with
/// `UUID.Zero` as the group id (974, 987, 999). The duplicate name is read
/// through `GetGroupRecord(requester, UUID.Zero, name)` (972), the same read
/// [`group_names`] makes and this one with an empty string in place of its null
/// name argument; the zero id makes it a read by name, and the two connectors
/// treat the two arguments the same way (`groups.rs`'s `group_record`).
///
/// The money gate (992-1002) is the pin's shape and never refuses at the pin.
/// The shipped `SampleMoneyModule` answers `GroupCreationCharge` 0 (115-118) and
/// `AmountCovered` true (792-795), so the charge test at 998 never fails and
/// `"Insufficient funds to create a group."` (999) is unreachable with it; the
/// `ApplyCharge` at 1010-1011 is dead twice over, because both of its overloads
/// have empty bodies (200-206). No test asserts this: an empty-body test would
/// report a green run for an assertion that ran nothing, so the reading lives
/// here and `docs/found/Q759.md` records why the row names a text the pin
/// cannot send.
///
/// Q759's third FIX moved the level this gate reads. The pin reads it off the
/// scene presence — `TryGetScenePresence` at 981, `avatar.GodController.UserLevel`
/// at 985 — and **skips the test entirely when there is no presence**, so an
/// agent the region has not attached creates a group at any gate. Ferroan read
/// the same number off the staff cache the frame's parcel element holds
/// (`install_agent_rules` in `main.rs` feeds it), which expires after an hour
/// and purges on access (`staff.rs` `LevelCache`), and applied the test
/// whatever the frame held. A resident who was attached, eligible and sitting
/// in the region therefore lost the right to create a group an hour after their
/// last account read, which the pin cannot do: `ScenePresence` stores the level
/// on the controller at construction (`ScenePresence.cs` 1208-1217) and never
/// reads the cache again.
///
/// The level now comes from the presence's own controller, through
/// [`ferroan_scene::TerrainFrame::viewer_level`], the frame's one live read of
/// the `GodController` the viewer's link carries (Q912 FIX 7). `None` is the
/// pin's `avatar == null` and skips the test, so the divergence above is gone in
/// the direction that matters: the door can only refuse what the presence
/// itself holds, and it holds what the account said when the viewer arrived.
/// `docs/found/Q759.md` records the change.
pub(super) fn group_create(
    groups: GroupsClient,
    names: Arc<dyn NameSource>,
    frame: Arc<ferroan_scene::TerrainFrame>,
    agent: Uuid,
    name: String,
    settings: SceneGroupSettings,
) -> SceneAnswer {
    if !groups.registered() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    // Q759's second FIX: the create answers in three parts and not one, because
    // the pin sends them at three moments behind three reads. The channel is
    // bounded at the count of parts one create can raise — the (340) at 1013,
    // the 387 and the title at 1640-1649, the rows at 1552 — so the driver
    // never waits for room and no readout is due: the bound that can be hit is
    // the circuit's queue of requests, which is `client.group-requests` and
    // already reported.
    let (parts, answers) = mpsc::channel(GROUP_ANSWER_PARTS);
    // Q759's fifth FIX: a create against the local connector writes the group
    // and then its roles and its founder's membership as separate statements
    // (`GroupsService.cs` 197-212), so a circuit that goes away while the driver
    // is between two of them leaves the name taken with no founder in it and
    // every later create of that name refused as a duplicate by the read at the
    // top of `create_parts`. The pin's engine lets a running action finish
    // (`JobEngine.cs` 225, 246) and has no branch of its own here, so the driver
    // is marked and the circuit waits it out — releasing its queue first, which
    // is the half of the pin's `Stop()` that disposes the job collection
    // (121-124). A create against another grid is not marked: that grid's own
    // engine finishes its own create, and waiting on a request to it would
    // retain a task per disconnected viewer. The read is taken before `groups`
    // moves into the driver.
    //
    // Q759's sixth FIX narrows what the mark holds. The fifth FIX marked the
    // whole driver, which is wider than the writes: `create_parts` answers the
    // (340) and then reads the founder's group data and the membership rows
    // behind it, and the account read inside the first of those can wait 30
    // seconds. The hold below is given up by the driver the moment the durable
    // write returns, so a circuit that goes away is waited out only across the
    // store's own statements and the reply-only reads after them are cancelled
    // with the driver.
    //
    // Q759's seventh FIX narrows it in the other direction. The sixth FIX still
    // took the mark before the driver ran, and a create's driver opens with the
    // duplicate-name read (`GroupsModule.cs` 972-976) and the level gate
    // (981-988), either of which can stall on the store; a circuit that went away
    // during one was waited out across a read that had written nothing. The mark
    // below is therefore not a claim that the write has begun but a claim that the
    // driver *may* begin one here, and the hold carries the phase that says when
    // it has: `create_parts` takes one of the region's shared write places
    // immediately before `GroupsService.CreateGroup` and gives it back when that
    // call returns, marking the driver writing across exactly that span. The
    // reads in front of the place and the wait for the place itself are cancelled
    // with the driver, and so are the reply-only reads behind it.
    //
    // The places are also what bounds the retention across circuits. Every
    // circuit gets its own worker and its own in-flight count, so a driver waited
    // out per departed circuit retains one worker each with no aggregate figure
    // over them; a driver is now retained only while it holds one of these places,
    // and there are four of them for the whole region's store. Both reads are
    // taken before `groups` moves into the driver.
    let write_slots = groups.create_write_slots();
    let (hold_release, hold) = if write_slots.is_some() {
        let (release, hold) = WriteHold::channel();
        (Some(release), Some(hold))
    } else {
        (None, None)
    };
    let driver = create_parts(
        parts,
        groups,
        names,
        frame,
        agent,
        name,
        settings,
        write_slots,
        hold_release,
    );
    match hold {
        Some(hold) => SceneAnswer::parts_holding_writes(driver, answers, hold),
        None => SceneAnswer::parts(driver, answers),
    }
}

/// The driver behind [`group_create`], in the pin's order and with the pin's
/// stopping points: every return below is a place `CreateGroup` (968-1022)
/// sends its (340) and stops.
///
/// Q759's seventh FIX puts one of the region's shared write places between the
/// level gate and `create_group`, and gives it back when that call returns: the
/// driver is marked writing across exactly that span and no wider, so a circuit
/// that goes away during the duplicate-name read at 972-976, the level gate at
/// 981-988 or the wait for the place is cancelled with this driver and has
/// written nothing. The places are also the aggregate bound the per-circuit
/// in-flight count cannot give: at most `MAX_CREATE_WRITE_SLOTS` drivers can be
/// retained for the whole region's store, whichever number of circuits left.
/// Every return above the write leaves the hold unreleased, and dropping the half
/// resolves a waiting worker the same way.
///
/// A refusal the frame made — a connector that errored — is pushed as
/// [`SceneRefused`] rather than returned, because the parts shape has one
/// answer per part and the circuit's worker forwards each through the same
/// closure a single answer goes through. That closure maps a refusal to no
/// packet, which is what the old single-answer form did with `Err(SceneRefused)`.
///
/// The two reads after 1013 are the pin's and are not wrapped in anything:
/// `SendAgentGroupDataUpdate` (1529-1556) has no `try`/`catch`, so a throw in
/// `SendDataUpdate` at 1550 prevents the rows read at 1552 from running, and a
/// throw there prevents 1555. What each failure costs is therefore the parts
/// behind it and nothing in front of it: one whose founder data could not be read
/// answers the (340) alone, and one whose rows could not be read answers the
/// (340) and the 387. Neither answers nothing, because by then the group is
/// stored and the charge spent either way, and silence about a create that took
/// is the one answer the pin cannot give.
#[allow(clippy::too_many_arguments)]
async fn create_parts(
    parts: mpsc::Sender<SceneResult>,
    groups: GroupsClient,
    names: Arc<dyn NameSource>,
    frame: Arc<ferroan_scene::TerrainFrame>,
    agent: Uuid,
    name: String,
    settings: SceneGroupSettings,
    write_slots: Option<Arc<CreateWriteSlots>>,
    hold: Option<WriteHoldRelease>,
) {
    // 972-976: a name the store already answers refuses before anything else is
    // read or written.
    let existing = match groups.group_record(agent, Uuid::nil(), Some(&name)).await {
        Ok(existing) => existing,
        Err(error) => {
            tracing::error!("ferroan-region: group name lookup failed: {error}");
            let _ = parts.send(Err(SceneRefused)).await;
            return;
        }
    };
    if existing.is_some() {
        let _ = parts
            .send(Ok(SceneReply::CreateGroup(SceneGroupReply {
                group_id: Uuid::nil(),
                success: false,
                message: "A group with the same name already exists.".to_string(),
            })))
            .await;
        return;
    }
    // 981-988: the level gate, and only for an agent the region holds a
    // presence for. The read is the frame's one door to the presence's
    // `GodController.UserLevel` — `TerrainFrame::viewer_level`, Q912 FIX 7 —
    // which answers `None` when no viewer carries the agent. That is the pin's
    // `avatar == null` at 983, and the pin skips the test rather than reading a
    // zero through it.
    //
    // A read the frame refuses or fails is logged and then read the same way,
    // which admits. The other direction would refuse a grid god over an internal
    // error, and the pin has no branch of its own to follow here: 983 tests the
    // presence and nothing else can fail between the test and the level.
    let level = match frame.viewer_level(agent) {
        Ok(pending) => match pending.wait().await {
            Ok(level) => level,
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the presence level for {agent} could not be read: {error}; the create gate skips its test as 983 does for a missing presence"
                );
                None
            }
        },
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the presence level read for {agent} was refused: {error}; the create gate skips its test as 983 does for a missing presence"
            );
            None
        }
    };
    if let Some(level) = level {
        let required = groups.level_group_create();
        if level < required {
            let _ = parts
                .send(Ok(SceneReply::CreateGroup(SceneGroupReply {
                    group_id: Uuid::nil(),
                    success: false,
                    message: format!(
                        "Insufficient permissions to create a group. Requires level {required}"
                    ),
                })))
                .await;
            return;
        }
    }
    // 990-1000's funds test is unreachable with the shipped connector and is
    // not ported; the doc above says why.
    //
    // Q759's seventh FIX: one of the region's shared places is taken here and
    // here alone, at the last point before the store is written, and the driver
    // is marked writing across exactly that span. Everything above it — the
    // duplicate-name read at 972-976, the level gate at 981-988 and the wait for
    // the place — is cancellable with the circuit and has written nothing, which
    // is what the sixth FIX could not say of its own mark: that mark was taken
    // before this driver ran, so a circuit that went away during either read was
    // waited out across a read that had written nothing, and once per departed
    // circuit at that. The place is the aggregate figure the per-circuit
    // in-flight count never sees.
    let place = match write_slots.as_ref() {
        Some(slots) => match slots.take().await {
            Some(place) => Some(place),
            None => {
                tracing::error!(
                    "ferroan-region: the group create write-slot budget is closed and gave no place; the create runs unmarked and is cancelled with its circuit rather than retained without a place the figure does not bound"
                );
                None
            }
        },
        None => None,
    };
    // A create that could not take a place runs unmarked and not without one: the
    // driver is retained only while it holds a place, and a retention the figure
    // did not authorise is not a retention the figure bounds.
    if place.is_some()
        && let Some(hold) = &hold
    {
        hold.begin();
    }
    let created = groups
        .create_group(
            agent,
            &name,
            &settings.charter,
            settings.show_in_list,
            settings.insignia_id,
            settings.membership_fee,
            settings.open_enrollment,
            settings.allow_publish,
            settings.mature_publish,
            agent,
        )
        .await;
    // The place goes back first, so the fact the worker waits on — the driver is
    // no longer inside the write — is witnessed by the figure and not by the hold
    // alone.
    drop(place);
    // Q759's sixth FIX: the durable write is over whatever it answered — the
    // group row and the three roles and the founder's membership are in the
    // store (`GroupsService.cs` 197-212) — so the hold is given up here and not
    // after the reply-only reads below. A circuit that has gone away is waited
    // out only across the write; the account lookup `agent_group_data` enters
    // next, which carries a 30-second timeout, is cancelled with the driver when
    // the hold is released after that circuit went. A refusal above this point —
    // a duplicate name, a level gate — returned without releasing, and dropping
    // the half resolves a waiting hold the same way.
    if let Some(hold) = hold {
        hold.release();
    }
    let (group_id, reason) = match created {
        Ok(created) => created,
        Err(error) => {
            tracing::error!("ferroan-region: group create failed: {error}");
            let _ = parts.send(Err(SceneRefused)).await;
            return;
        }
    };
    if group_id.is_nil() {
        // 1019: the service refused, and its own reason is the message.
        // On a remote connector that reason is text from the grid, which the
        // circuit cuts to the (340)'s field width and reports.
        let _ = parts
            .send(Ok(SceneReply::CreateGroup(SceneGroupReply {
                group_id,
                success: false,
                message: reason,
            })))
            .await;
        return;
    }
    // 1013: the reply, before any read below it. This is the part Q759's second
    // FIX exists for: the account read at 1627 has nothing to do with the
    // viewer's create, and carrying the reply behind it made the viewer wait
    // for a lookup of its own name.
    let _ = parts
        .send(Ok(SceneReply::CreateGroup(SceneGroupReply {
            group_id,
            success: true,
            message: "Group created successfully".to_string(),
        })))
        .await;
    // 1016, and 1550 inside it: the 387 and the title.
    let (agent_data, title) = match agent_group_data(groups.clone(), names, agent).await {
        Ok(update) => update,
        Err(SceneRefused) => {
            // The cause is logged at the read; what is logged here is the
            // consequence, which is the rows never being asked for.
            tracing::warn!(
                "ferroan-region: a create took but its founder's group data could not be read, so no 387 follows the 340"
            );
            return;
        }
    };
    let _ = parts
        .send(Ok(SceneReply::CreateGroupAgentData(agent_data, title)))
        .await;
    // 1552-1555: the rows, last.
    let memberships = match agent_group_rows(groups, agent).await {
        Ok(rows) => rows,
        Err(SceneRefused) => {
            tracing::warn!(
                "ferroan-region: a create took and its 387 went out, but the membership rows could not be read"
            );
            return;
        }
    };
    let _ = parts
        .send(Ok(SceneReply::CreateGroupMemberships(memberships)))
        .await;
}

/// `GroupsModule.UpdateGroupInfo` (949-958) for one (341): the service call and
/// an alert on a false return.
///
/// The alert's text is the empty string. The module declares `reason` empty
/// (954) and neither connector ever writes to it — the remote one initialises
/// `r` empty and assigns it from the wrapper's bool without touching it
/// (`GroupsServiceRemoteConnectorModule.cs` 171-179), and the local one's
/// `UpdateGroup` returns a bool with no out parameter at all
/// (`GroupsService.cs` 217-248) — so what a refused update raises is
/// `SendAgentAlertMessage("", false)` (957), and the slash rule at
/// `LLClientView.cs` 3237-3238 turns the empty text into the single byte "/".
/// The circuit applies that rule; this bridge supplies the text.
///
/// The permission test is the service's and not the module's: the module's own
/// comment at 953 says so, and `GroupsService.UpdateGroup` runs
/// `GroupRules.For(...).MayChangeGroup()` before it writes. A non-member's update
/// is therefore a false return and an alert, not a refusal, and an update that
/// took answers [`SceneReply::Applied`] with no packet.
pub(super) fn group_update(
    groups: GroupsClient,
    agent: Uuid,
    group: Uuid,
    settings: SceneGroupSettings,
) -> SceneAnswer {
    if !groups.registered() {
        return SceneAnswer::Ready(Ok(SceneReply::Missing));
    }
    SceneAnswer::wait(async move {
        let changed = match groups
            .update_group(
                agent,
                group,
                &settings.charter,
                settings.show_in_list,
                settings.insignia_id,
                settings.membership_fee,
                settings.open_enrollment,
                settings.allow_publish,
                settings.mature_publish,
            )
            .await
        {
            Ok(changed) => changed,
            Err(error) => {
                tracing::error!("ferroan-region: group update failed: {error}");
                return Err(SceneRefused);
            }
        };
        if changed {
            return Ok(SceneReply::Applied);
        }
        Ok(SceneReply::UpdateGroup(String::new()))
    })
}

/// `GroupsModule.SetGroupAcceptNotices` (960-966) for one (370): the two flags
/// stored through `UpdateMembership` (`GroupsService.cs` 865-882) and **no
/// packet**. The module sends nothing, so the answer is the pin's own silence
/// and the circuit queues nothing for it; the bridge exists so the store runs on
/// the circuit's one group worker rather than on a task of its own, as the
/// registration at 8688 puts the pin's on its `m_asyncPacketProcess` engine
/// (Q759 FIX 1), and so a failed store is logged rather than swallowed.
///
/// Both the requester and the target are the agent itself (965), which is what
/// the `SameAgent` test guarding `UpdateMembership` at 868 is for: a viewer can
/// only ever change its own two flags, and a membership row the agent does not
/// hold is skipped rather than refused (875-876). `SameAgent` itself
/// (`GroupsService.cs` 1258-1259) compares with `OrdinalIgnoreCase`.
pub(super) fn group_accept_notices(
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
        let chosen = agent.to_string();
        match groups
            .update_membership(agent, &chosen, group, accept_notices, list_in_profile)
            .await
        {
            Ok(()) => Ok(SceneReply::Applied),
            Err(error) => {
                tracing::error!("ferroan-region: group notice flags update failed: {error}");
                Err(SceneRefused)
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_client::{MAX_CREATE_WRITE_SLOTS, NameFuture};
    use ferroan_config::Config;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    /// A name source that knows nobody, so `agent_group_update` takes the
    /// fallback at 1634-1638 and the tests read `Unknown`/`Unknown`. Nothing
    /// here is about names; the fallback is the pin's own and the three
    /// requests are not.
    struct Unknown;

    impl NameSource for Unknown {
        fn account(&self, _id: Uuid) -> NameFuture {
            Box::pin(std::future::ready(None))
        }

        fn grid_user(&self, _id: Uuid) -> NameFuture {
            Box::pin(std::future::ready(None))
        }
    }

    /// A name source whose account read is held open, the shape the configured
    /// account service can be for: `agent_group_data` reaches it through
    /// `names.account` and `grid.rs`'s `account_name` gives it a 30-second
    /// timeout. This is the reply-only read Q759's sixth FIX cancels on a
    /// disconnect, and the one the driver is held in while the durable write is
    /// already finished.
    ///
    /// Two flags witness it. `entered` rises when the read begins, so a test can
    /// drive the create to the point the driver parks. `released` rides the read
    /// and not its completion, so it rises when the driver is dropped mid-read —
    /// which is what a circuit that went away does — and not when the account
    /// service answers, which the gate never lets it.
    struct HeldNames {
        gate: Arc<tokio::sync::Semaphore>,
        entered: Arc<AtomicBool>,
        released: Arc<AtomicBool>,
    }

    impl NameSource for HeldNames {
        fn account(&self, _id: Uuid) -> NameFuture {
            let gate = Arc::clone(&self.gate);
            let entered = Arc::clone(&self.entered);
            let released = Arc::clone(&self.released);
            Box::pin(async move {
                // The witness rides the read and not its completion, so it rises
                // when the read is dropped and the account service never answers.
                struct Rise(Arc<AtomicBool>);
                impl Drop for Rise {
                    fn drop(&mut self) {
                        self.0.store(true, Ordering::SeqCst);
                    }
                }
                let _rise = Rise(released);
                entered.store(true, Ordering::SeqCst);
                // Held open: the gate is never granted, so this read ends only
                // by being dropped with the driver holding it.
                let _permit = gate.acquire().await;
                None
            })
        }

        fn grid_user(&self, _id: Uuid) -> NameFuture {
            Box::pin(std::future::ready(None))
        }
    }

    /// A frame with no parcel map and no presence. Q759's third FIX reads the
    /// create gate off the presence's own controller and not off the parcel
    /// element, so an empty frame is the pin's `avatar == null` (981-983) and
    /// the gate is skipped; [`attach`] is what puts a presence there.
    fn frame() -> Arc<ferroan_scene::TerrainFrame> {
        Arc::new(ferroan_scene::TerrainFrame::start_without_map().unwrap())
    }

    /// Seat `agent` on `frame` with a controller carrying `level`, the way a
    /// viewer arrives in production: `circuit_dispatch.rs` 1098-1099 reads the
    /// account level, `StaffGate::god_controller` builds the controller with it
    /// as `m_userLevel` (`GodController.cs` 66), and the frame's attach arm
    /// stores the controller on the viewer's link, which
    /// [`ferroan_scene::TerrainFrame::viewer_level`] reads back (Q912 FIX 7).
    /// The pose and the look are the ones `main.rs`'s own attach helper uses and
    /// nothing here reads them; the arrival is left out because the link is
    /// written at attach and not at arrival.
    async fn attach(frame: &ferroan_scene::TerrainFrame, agent: Uuid, level: i32) {
        let link = ferroan_scene::ViewerLink {
            feed: frame.new_feed(),
            seeds_sent: Arc::new(true.into()),
            circuit_open: Arc::new(true.into()),
            look: Arc::new(ferroan_scene::AvatarLook {
                outfit: Default::default(),
                first_name: "Test".into(),
                last_name: "User".into(),
                title: String::new(),
                texture: Vec::new(),
                visual_params: Vec::new(),
                height: 1.8,
                hover: 0.0,
            }),
            teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
            rights: Default::default(),
            god: ferroan_scene::GodController::new(0, false, false).with_user_level(level),
        };
        frame.attach(agent, link).unwrap().wait().await.unwrap();
    }

    /// Every part a bridge's driver raises, in the order it raised them.
    ///
    /// Q759's second FIX made the create a [`SceneAnswer::Parts`], which hands
    /// the circuit's worker the driver and the receiver and which
    /// [`SceneAnswer::reply`] refuses — it drives the driver, drops every part
    /// and answers the refusal, because a caller that cannot express three parts
    /// is told the post produced no answer rather than handed one of the three.
    /// A test plays the worker: the same two operations `spawn_group_requests`
    /// performs, read together so that neither the driver nor the receiver can
    /// block on the other.
    async fn parts_of(answer: SceneAnswer) -> Vec<SceneResult> {
        let SceneAnswer::Parts(mut driver, mut parts, _) = answer else {
            panic!("the bridge did not answer in parts");
        };
        let mut collected = Vec::new();
        loop {
            tokio::select! {
                part = parts.recv() => match part {
                    Some(result) => collected.push(result),
                    None => break,
                },
                _ = &mut driver => {
                    while let Some(result) = parts.recv().await {
                        collected.push(result);
                    }
                    break;
                }
            }
        }
        collected
    }

    /// Whether a bridge's parts driver is marked as holding writes this region
    /// has already begun, which is what tells the circuit's worker to wait a
    /// disconnected create out rather than drop it (Q759's fifth FIX). Read off
    /// the answer and not off the connector, because the mark is the bridge's to
    /// make and the worker's to read. Since the sixth FIX the mark carries a
    /// [`WriteHold`] the driver gives up at the durable write's end, so a marked
    /// driver is one holding `Some` and an unmarked one `None`.
    fn holds_writes(answer: &SceneAnswer) -> bool {
        match answer {
            SceneAnswer::Parts(_, _, hold) => hold.is_some(),
            other => panic!("the bridge did not answer in parts: {other:?}"),
        }
    }

    /// The record the store holds for `group` now, which is the read-back Q759's
    /// fourth FIX asks for: the bridge's bool says nothing about the write,
    /// because the local connector's true is unconditional
    /// (`groups.rs` 2636-2651).
    async fn record(groups: &GroupsClient, group: Uuid) -> ferroan_services::groups::GroupRecord {
        groups
            .group_record(Uuid::nil(), group, None)
            .await
            .expect("the seeded store answers a record")
            .expect("the seeded group has a record")
    }

    fn names() -> Arc<dyn NameSource> {
        Arc::new(Unknown)
    }

    fn settings(charter: &str) -> SceneGroupSettings {
        SceneGroupSettings {
            charter: charter.to_owned(),
            show_in_list: true,
            insignia_id: Uuid::nil(),
            membership_fee: 0,
            open_enrollment: false,
            allow_publish: false,
            mature_publish: false,
        }
    }

    /// The founder of `fixtures/group-memberships/seed.sql`: a member of East
    /// and West, and East's Officers role.
    const MEMBER: Uuid = Uuid::from_u128(1);
    /// East's owner.
    const OWNER: Uuid = Uuid::from_u128(2);
    const EAST: Uuid = Uuid::from_u128(10);
    /// The group a remote stub answers a create with: the id
    /// `fixtures/group-bytes/group-bytes.txt` records as the created group's, so
    /// the stub and the recording name the same group.
    const CREATED: Uuid = Uuid::from_u128(0x12345678_12345678_12345678_12345678);

    fn fixture(path: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures")
            .join(path)
    }

    fn connection(path: &std::path::Path) -> String {
        format!("Data Source={};Version=3", path.display())
    }

    struct Scratch {
        dir: ferroan_testkit::TempDir,
    }

    impl Scratch {
        fn new() -> Self {
            Self {
                dir: ferroan_testkit::TempDir::new("ferroan-q759"),
            }
        }

        fn groups(&self, name: &str) -> std::path::PathBuf {
            let dest = self.dir.path().join(name);
            std::fs::copy(fixture("db/sqlite/os_groups_Store.db"), &dest).unwrap();
            dest
        }

        fn griduser(&self) -> std::path::PathBuf {
            let dest = self.dir.path().join("griduser.db");
            std::fs::copy(fixture("db/sqlite/GridUserStore.db"), &dest).unwrap();
            dest
        }
    }

    async fn apply_sql(path: &std::path::Path, sql: &str) {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(
                sqlx::sqlite::SqliteConnectOptions::new()
                    .filename(path)
                    .create_if_missing(false),
            )
            .await
            .unwrap();
        sqlx::raw_sql(sql).execute(&pool).await.unwrap();
        ferroan_db::close_sqlx_pool(&pool).await;
    }

    fn local_ini(connection: &str, user_connection: &str) -> Config {
        let mut config = Config::parse(
            "[Groups]\nEnabled=true\nModule=Groups Module V2\nServicesConnectorModule=Groups Local Service Connector\n",
        )
        .unwrap();
        config.set(
            "DatabaseService",
            "StorageProvider",
            "OpenSim.Data.SQLite.dll",
        );
        config.set("Groups", "ConnectionString", connection);
        config.set("Groups", "Realm", "os_groups");
        config.set("GridUserService", "ConnectionString", user_connection);
        config
    }

    /// The seeded store over the local connector, the shape a shipped region
    /// runs: `GroupsModule.Initialise`'s gates all pass and `CreateGroup` (968)
    /// reaches `GroupsServiceLocalConnectorModule`. `level` sets
    /// `[Groups] LevelGroupCreate`, absent leaving the shipped zero.
    ///
    /// The client comes back beside the folder, and the test closes it before the
    /// guard drops: the service holds a pool on both database files and the
    /// retention pass holds the store open behind them, so a client left open
    /// keeps both files open past the test body and the folder cannot be removed
    /// (docs/TESTING.md). Every clone is the same service, so closing any one of
    /// them closes the pools.
    async fn seeded(level: Option<&str>) -> (Scratch, GroupsClient) {
        let scratch = Scratch::new();
        let db = scratch.groups("groups.db");
        let user = scratch.griduser();
        apply_sql(
            &db,
            include_str!("../../../fixtures/group-memberships/seed.sql"),
        )
        .await;
        let mut config = local_ini(&connection(&db), &connection(&user));
        if let Some(level) = level {
            config.set("Groups", "LevelGroupCreate", level);
        }
        let client = GroupsClient::open(&config).await.unwrap();
        assert!(client.registered());
        (scratch, client)
    }

    /// A Robust stub on the loopback, answering every `POST /groups` with
    /// `answer`. The remote connector is the only shape that can answer a
    /// create with a reason or an update with false, which the local module's
    /// unconditional true cannot reach.
    async fn stub_robust(
        answer: impl Fn(&str) -> String + Send + Sync + 'static,
    ) -> (GroupsClient, tokio::task::JoinHandle<()>) {
        use axum::{Router, http::StatusCode, routing::post};
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut config = Config::parse(
            "[Groups]\nEnabled=true\nModule=Groups Module V2\nServicesConnectorModule=Groups Remote Service Connector\n",
        )
        .unwrap();
        config.set(
            "Groups",
            "GroupsServerURI",
            &format!("http://{}/", socket.local_addr().unwrap()),
        );
        let answer = Arc::new(answer);
        let kept = Arc::clone(&answer);
        let app = Router::new().route(
            "/groups",
            post(move |body: String| {
                let kept = Arc::clone(&kept);
                async move { (StatusCode::OK, kept(&body)) }
            }),
        );
        let task = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        (GroupsClient::from_config(&config).unwrap(), task)
    }

    /// A reply with no `RESULT`, which `result_rows` reads as no record: the
    /// name lookup finds nothing and the bridge goes on past its first check.
    const NO_RECORD: &str = "<?xml version=\"1.0\"?><ServerResponse><OK>1</OK></ServerResponse>";

    /// `GroupsModule.CreateGroup` 1019: the service refused, and its own
    /// reason is the message. `HandleAddOrUpdateGroup`'s `NullResult` (279-288)
    /// is the shape the remote connector reads.
    fn refused_with(reason: &str) -> String {
        format!(
            "<?xml version=\"1.0\"?><ServerResponse><RESULT>NULL</RESULT><REASON>{reason}</REASON></ServerResponse>"
        )
    }

    /// The pin's three guards are one test: with no connector registered every
    /// request answers [`SceneReply::Missing`], which the circuit maps to no
    /// packet at all. `m_GroupsModule is null` returns at 12072-12073,
    /// 12090-12091 and 12107-12108 before any of the three reads its packet.
    #[tokio::test]
    async fn a_region_with_no_groups_module_answers_missing_for_all_three() {
        let groups = GroupsClient::default();
        assert!(!groups.registered());
        let (created, updated, notices) = (
            group_create(
                groups.clone(),
                names(),
                frame(),
                MEMBER,
                "East".to_owned(),
                settings("A charter"),
            ),
            group_update(groups.clone(), MEMBER, EAST, settings("A charter")),
            group_accept_notices(groups.clone(), MEMBER, EAST, true, true),
        );
        for (label, answer) in [("339", created), ("341", updated), ("370", notices)] {
            assert!(
                matches!(answer.reply().await, Ok(SceneReply::Missing)),
                "{label}: a region with no groups module answered something else"
            );
        }
    }

    /// 974: the name is taken, and the reply is the module's own text with the
    /// zero group id and no update. The lookup runs before the service is
    /// asked, so the store is never write-touched — a second create under the
    /// same name answers the same refusal rather than the service's.
    #[tokio::test]
    async fn a_name_that_is_taken_is_refused_before_the_service_is_asked() {
        let (scratch, groups) = seeded(None).await;
        let parts = parts_of(group_create(
            groups.clone(),
            names(),
            frame(),
            OWNER,
            "East".to_owned(),
            settings("A charter"),
        ))
        .await;
        // One part and not three: 974 sends the reply and returns, so nothing
        // the founder's group data would carry is read or sent. Q759's second
        // FIX is what makes this countable — the old shape had one answer and
        // no way to say how much of it there should have been.
        assert_eq!(
            parts.len(),
            1,
            "974: a taken name raised {} part(s) and the module sends the reply and stops",
            parts.len()
        );
        assert!(
            matches!(
                &parts[0],
                Ok(SceneReply::CreateGroup(reply))
                    if reply.group_id.is_nil()
                        && !reply.success
                        && reply.message == "A group with the same name already exists."
            ),
            "974: a taken name answered something other than the module's refusal"
        );
        groups.close().await;
        scratch.dir.assert_removed();
    }

    /// 985-987: the requester's level against `m_levelGroupCreate`, and the
    /// text is `String.Format`'s with the configured level in it.
    ///
    /// Q759's third FIX moved where the level comes from. It is the presence's
    /// own `m_userLevel` — `ScenePresence.cs` 1208-1217 stores the account level
    /// on the controller once and `GroupsModule.cs` 985 reads it back off the
    /// presence — and not the staff cache the frame's parcel element holds,
    /// which expires after an hour and purges on access (`staff.rs`
    /// `LevelCache`). An eligible resident therefore keeps the right to create a
    /// group for as long as they are attached, whatever the cache did. The half
    /// of that which is about the cache is measured in `staff.rs`, in
    /// `the_level_a_controller_holds_outlives_the_account_cache`, where the
    /// cache and the clock are; what is measured here is the read.
    ///
    /// Both halves are red on the code this replaced, which read
    /// `frame.parcels().user_level(agent)` and so answered `None` for a frame
    /// with no parcel map — the level an agent the region knows nothing about
    /// holds — and refused it at any positive gate.
    #[tokio::test]
    async fn a_level_below_the_configured_gate_is_refused_with_the_gate_in_the_text() {
        // Three stores in one test, and each phase closes its client before the
        // next one opens: the client holds a pool on both files, and a pool left
        // open keeps the folder its guard has to remove (docs/TESTING.md).
        let (first, groups) = seeded(Some("5")).await;
        assert_eq!(groups.level_group_create(), 5);
        let resident = frame();
        attach(&resident, OWNER, 1).await;
        let parts = parts_of(group_create(
            groups.clone(),
            names(),
            resident,
            OWNER,
            "New Group".to_owned(),
            settings("A charter"),
        ))
        .await;
        assert_eq!(
            parts.len(),
            1,
            "987: a refused create raised {} part(s) and the module sends the reply and stops",
            parts.len()
        );
        assert!(
            matches!(
                &parts[0],
                Ok(SceneReply::CreateGroup(reply))
                    if reply.group_id.is_nil()
                        && !reply.success
                        && reply.message
                            == "Insufficient permissions to create a group. Requires level 5"
            ),
            "985-987: a level below the gate answered something other than the refusal"
        );
        groups.close().await;

        // An eligible resident is admitted, and the level is the one the
        // presence was built with: five against a gate of five, which is the
        // boundary `GroupsModule.cs` 985's `<` draws.
        let (second, groups) = seeded(Some("5")).await;
        let resident = frame();
        attach(&resident, OWNER, 5).await;
        let parts = parts_of(group_create(
            groups.clone(),
            names(),
            resident,
            OWNER,
            "New Group".to_owned(),
            settings("A charter"),
        ))
        .await;
        assert!(
            matches!(
                &parts[0],
                Ok(SceneReply::CreateGroup(reply)) if reply.success && !reply.group_id.is_nil()
            ),
            "985: a resident at the gate was refused, which is the gate's own `<` read as `<=`"
        );
        groups.close().await;

        // The gate is the shipped zero, and with it every level passes: the
        // same request reaches the service and creates the group.
        let (third, groups) = seeded(None).await;
        assert_eq!(groups.level_group_create(), 0);
        let resident = frame();
        attach(&resident, OWNER, 0).await;
        let parts = parts_of(group_create(
            groups.clone(),
            names(),
            resident,
            OWNER,
            "New Group".to_owned(),
            settings("A charter"),
        ))
        .await;
        assert!(
            matches!(
                &parts[0],
                Ok(SceneReply::CreateGroup(reply)) if reply.success && !reply.group_id.is_nil()
            ),
            "the shipped gate of zero refused a create it should have allowed"
        );
        groups.close().await;
        first.dir.assert_removed();
        second.dir.assert_removed();
        third.dir.assert_removed();
    }

    /// 981-983: `TryGetScenePresence` answers whether to look at all, and the
    /// pin takes its caller past the gate when there is no presence — an agent
    /// the region has not attached creates a group at any configured level.
    ///
    /// Q759's third FIX removed the divergence this used to record. Ferroan read
    /// the level off the staff cache and applied the gate whatever the frame
    /// held, reading a missing level as the 0 a missing account stores, which
    /// refused where the pin allows. The frame answers `None` for an agent no
    /// viewer carries, which is the pin's `avatar == null`, and the test is
    /// skipped with it. `docs/found/Q759.md` records the change.
    #[tokio::test]
    async fn the_gate_is_skipped_for_an_agent_the_region_holds_no_presence() {
        let (first, groups) = seeded(Some("5")).await;
        assert_eq!(groups.level_group_create(), 5);
        // A frame the region has attached nobody to, and an agent it has never
        // heard of: the level door answers `None` for both.
        let resident = frame();
        assert_eq!(
            resident.viewer_level(OWNER).unwrap().wait().await.unwrap(),
            None
        );
        let parts = parts_of(group_create(
            groups.clone(),
            names(),
            resident,
            OWNER,
            "New Group".to_owned(),
            settings("A charter"),
        ))
        .await;
        assert!(
            matches!(
                &parts[0],
                Ok(SceneReply::CreateGroup(reply)) if reply.success && !reply.group_id.is_nil()
            ),
            "981-983: an agent with no presence was put through a gate the pin skips"
        );
        groups.close().await;

        // And the same request from an agent seated at a level below it is
        // refused, so the skip is the presence and not the frame.
        let (second, groups) = seeded(Some("5")).await;
        let resident = frame();
        attach(&resident, OWNER, 1).await;
        let parts = parts_of(group_create(
            groups.clone(),
            names(),
            resident,
            OWNER,
            "Other Group".to_owned(),
            settings("A charter"),
        ))
        .await;
        assert!(
            matches!(
                &parts[0],
                Ok(SceneReply::CreateGroup(reply)) if !reply.success
            ),
            "985: seating a presence below the gate did not put the create through it"
        );
        groups.close().await;
        first.dir.assert_removed();
        second.dir.assert_removed();
    }

    /// 1013-1016: the success reply, and then the founder's group data — the
    /// 387 and the membership rows `SendAgentGroupDataUpdate(remoteClient,
    /// true)` sends. The row's claim that Everyone, Officers and Owners exist
    /// after a Local create is the service's own and Q758's test reads it at
    /// the store; what this reads is the update the bridge carries beside the
    /// reply, which is the part 1016 adds. The creator's active group is the
    /// group just created and not the East it was before: `_AddAgentToGroup`
    /// (970-1003) ends by storing the principal's `ActiveGroupID` (997-1001),
    /// and `CreateGroup` calls it twice at 211-212, so the active membership
    /// `SendDataUpdate` reads at 1618-1624 is the new one.
    #[tokio::test]
    async fn a_create_that_takes_replies_success_and_carries_the_founder_update() {
        let (scratch, groups) = seeded(None).await;
        let parts = parts_of(group_create(
            groups.clone(),
            names(),
            frame(),
            MEMBER,
            "New Group".to_owned(),
            settings("The new charter"),
        ))
        .await;
        // Three parts, and the order is the pin's: 1013's reply, then 1550's 387
        // and title, then 1552's rows. Q759's second FIX is what makes the three
        // separable; before it one answer carried all three and the order could
        // not be read at all.
        assert_eq!(
            parts.len(),
            3,
            "1013-1016: a create that took raised {} part(s), and the pin sends three",
            parts.len()
        );
        let group_id = match &parts[0] {
            Ok(SceneReply::CreateGroup(reply)) => {
                assert!(!reply.group_id.is_nil(), "1013: the create answered no id");
                assert!(reply.success, "1013: a create that took answered false");
                assert_eq!(reply.message, "Group created successfully");
                reply.group_id
            }
            other => panic!("1013: a create that took answered {other:?}"),
        };
        let (agent_data, title) = match &parts[1] {
            Ok(SceneReply::CreateGroupAgentData(agent_data, title)) => (agent_data, title),
            other => panic!("1640-1649: the second part was not the 387 and the title: {other:?}"),
        };
        let memberships = match &parts[2] {
            Ok(SceneReply::CreateGroupMemberships(rows)) => rows,
            other => panic!("1552-1555: the third part was not the rows: {other:?}"),
        };
        assert_eq!(agent_data.active_group_id, group_id);
        assert_eq!(agent_data.group_name, "New Group");
        // The title is the selected role's (789 and 804-805): 211 stores the
        // Owners role as the membership's and 212 returns at 974-975 without
        // changing it, so the title is 208's `"Owner of " + name`. The role's
        // description, `Owners of the group`, is the adjacent argument and is
        // not what the 387 carries.
        assert_eq!(agent_data.group_title, "Owner of New Group");
        assert_eq!(title.as_str(), agent_data.group_title.as_str());
        // The name source knows nobody, so 1634-1638's fallback is what the
        // 387 carries.
        assert_eq!(agent_data.first_name, "Unknown");
        assert_eq!(agent_data.last_name, "Unknown");
        let mut rows: Vec<&str> = memberships
            .iter()
            .map(|row| row.group_name.as_str())
            .collect();
        rows.sort_unstable();
        assert_eq!(rows, ["East", "New Group", "West"]);
        groups.close().await;
        scratch.dir.assert_removed();
    }

    /// Q759's fifth FIX, the region's half: which connector's create is marked as
    /// holding writes, and what the mark is for.
    ///
    /// `GroupsService.CreateGroup` (169-215) stores the group row at 197 and then
    /// writes Everyone, Officers and Owners at 199-207 and the founder's
    /// membership at 209-212, six statements with no transaction around them —
    /// the pin's `SQLiteGroupsData` has none either — so a driver cancelled
    /// between two of them leaves the name taken with no founder in it, and the
    /// duplicate read at the top of `create_parts` refuses every later create of
    /// that name. The local connector is the only one whose writes are this
    /// region's own, so it is the only one whose driver is marked; the remote
    /// connector posts to another grid, whose own engine runs its own create to
    /// completion whatever this region does with the request.
    ///
    /// The read-back at the end is the review's: all three roles and the
    /// founder's membership, read out of the store the create wrote rather than
    /// inferred from the bridge's bool, which the local connector answers true
    /// unconditionally (`groups.rs` 2636-2651) and so witnesses nothing. TB331's
    /// dead second membership call is what leaves the founder out of Officers.
    ///
    /// **What this half does not witness.** The review asks for a hold taken
    /// between the stored row and the roles, a disconnect inside that hold and a
    /// resume after it. The hold and the disconnect are witnessed one layer up,
    /// in `circuit_groups.rs`'s
    /// `a_create_already_writing_is_released_from_its_backlog_and_waited_out`,
    /// whose driver parks between two writes; they are not witnessed here over
    /// the real service, because `GroupsStoreBackend` is a concrete enum and
    /// nothing between the bridge and SQLite can be made to pause. What this
    /// test adds is the two ends the synthetic driver cannot supply: that the
    /// mark is taken from the connector and not assumed, and that a create run
    /// through the real store ends with all three roles and the founder in two
    /// of them.
    #[tokio::test]
    async fn only_a_local_creates_driver_is_marked_as_holding_writes() {
        let (scratch, groups) = seeded(None).await;
        assert!(
            groups.create_writes_here(),
            "the local connector writes the store this region owns"
        );
        let local = group_create(
            groups.clone(),
            names(),
            frame(),
            MEMBER,
            "New Group".to_owned(),
            settings("The new charter"),
        );
        assert!(
            holds_writes(&local),
            "a local create's driver holds writes this region has begun, so a \
             circuit that goes away waits it out instead of dropping it between \
             two of them"
        );

        // The remote connector, which posts one request to another grid. The
        // stub is never reached: `group_create` hands back the driver without
        // awaiting it, and this test reads the mark and not the reply. The
        // `registered` assert is what keeps the negative below from passing for
        // the wrong reason — an unopened client answers false too.
        let (remote, task) = stub_robust(|_| NO_RECORD.to_owned()).await;
        assert!(
            remote.registered(),
            "the remote connector registered, so its false below is a false about \
             locality and not about a client that never opened"
        );
        assert!(
            !remote.create_writes_here(),
            "the remote connector writes another grid's store"
        );
        let remote_answer = group_create(
            remote,
            names(),
            frame(),
            MEMBER,
            "New Group".to_owned(),
            settings("The new charter"),
        );
        assert!(
            !holds_writes(&remote_answer),
            "a remote create's driver holds no write of this region's, so a \
             circuit that goes away drops it rather than retain a task per \
             disconnected viewer"
        );
        task.abort();

        // The local create, driven to its end, and then the store read back.
        let parts = parts_of(local).await;
        let group_id = match &parts[0] {
            Ok(SceneReply::CreateGroup(reply)) => {
                assert!(reply.success, "1013: a create that took answered false");
                reply.group_id
            }
            other => panic!("1013: a create that took answered {other:?}"),
        };
        let roles = groups
            .group_roles(Uuid::nil(), group_id)
            .await
            .expect("the seeded store answers the roles");
        let mut role_names: Vec<&str> = roles.iter().map(|role| role.name.as_str()).collect();
        role_names.sort_unstable();
        assert_eq!(
            role_names,
            ["Everyone", "Officers", "Owners"],
            "199-207: the create stored three roles"
        );
        let owners = roles
            .iter()
            .find(|role| role.name == "Owners")
            .expect("the Owners role")
            .role_id;
        let mut held: Vec<Uuid> = groups
            .group_role_members(MEMBER, group_id)
            .await
            .expect("the seeded store answers the membership")
            .into_iter()
            .map(|pair| pair.role_id)
            .collect();
        held.sort_unstable();
        assert_eq!(
            held,
            vec![Uuid::nil(), owners],
            "209-212: TB331 — the dead second membership call leaves the founder \
             holding Everyone and Owners and not Officers"
        );
        groups.close().await;
        scratch.dir.assert_removed();
    }

    /// Q759's seventh FIX, the region's half: the places are one region's and not
    /// one circuit's, and a create waits for one rather than writing without it.
    ///
    /// The review's finding is that the retention was unbounded in aggregate. Every
    /// circuit gets its own worker and its own in-flight count, so waiting one
    /// create out per departed circuit retains one worker and one admitted request
    /// each and the eight-request figure never sees their combined total. The
    /// places are that figure — and they are only that figure if every clone of the
    /// client spends from the same one, because `circuit_dispatch.rs` hands each
    /// circuit a clone of the region's [`GroupsClient`] and a clone that built a
    /// second budget would bound nothing.
    ///
    /// Both halves are witnessed here over the real seeded store. The first is the
    /// pointer: a clone's budget is the same `Arc` as the region's, and the remote
    /// connector — which writes another grid's store — has none. The second is
    /// behavioural: with every place held, a real [`group_create`] driven to its end
    /// does not reach the store and answers nothing, and the same create driven
    /// again once the places are given back writes the group and leaves the budget
    /// empty. The worker's half — what a circuit going away costs a create waiting
    /// for a place — is in `circuit_groups.rs`'s
    /// `writes_held_across_several_circuits_are_bounded_by_the_shared_places`.
    #[tokio::test]
    async fn every_circuit_spends_from_one_regions_shared_create_places() {
        let (scratch, groups) = seeded(None).await;
        let places = groups
            .create_write_slots()
            .expect("the local connector's create writes this region's store");
        assert_eq!(
            places.total(),
            MAX_CREATE_WRITE_SLOTS,
            "the region's budget is the figure `docs/limits/groups.create-write-slots.md` names"
        );
        // A clone, which is what every circuit after this one holds.
        let clone = groups.clone();
        let cloned = clone
            .create_write_slots()
            .expect("a clone of the local connector is the local connector too");
        assert!(
            Arc::ptr_eq(&places, &cloned),
            "a circuit's client spends from the region's budget and not from one of \
             its own, which would bound nothing"
        );

        // The remote connector, which posts one request to another grid. The
        // `registered` assert is what keeps the negative below from passing for the
        // wrong reason — an unopened client answers none too.
        let (remote, task) = stub_robust(|_| NO_RECORD.to_owned()).await;
        assert!(
            remote.registered(),
            "the remote connector registered, so its none below is about locality \
             and not about a client that never opened"
        );
        assert!(
            remote.create_write_slots().is_none(),
            "another grid's create is finished by that grid's own engine"
        );
        task.abort();

        // Every place held, the way four circuits inside their writes would hold it.
        let mut held = Vec::new();
        for _ in 0..places.total() {
            held.push(
                places
                    .take()
                    .await
                    .expect("a place is given while the budget is open"),
            );
        }
        assert_eq!(places.held(), places.total());

        // A real create over the real store, driven to its end while every place is
        // held. It cannot reach `GroupsService.CreateGroup`, so it answers nothing.
        let blocked = group_create(
            groups.clone(),
            names(),
            frame(),
            MEMBER,
            "New Group".to_owned(),
            settings("The new charter"),
        );
        let outcome = tokio::time::timeout(Duration::from_millis(500), parts_of(blocked)).await;
        assert!(
            outcome.is_err(),
            "a create with no place to take does not reach the store"
        );
        assert_eq!(
            places.held(),
            places.total(),
            "and the wait for a place leaked none of the budget"
        );

        // The places are given back, and the same create driven again writes the
        // group and leaves the budget empty.
        drop(held);
        assert_eq!(places.held(), 0);
        let parts = parts_of(group_create(
            clone,
            names(),
            frame(),
            MEMBER,
            "New Group".to_owned(),
            settings("The new charter"),
        ))
        .await;
        let group_id = match &parts[0] {
            Ok(SceneReply::CreateGroup(reply)) => {
                assert!(reply.success, "1013: a create that took answered false");
                reply.group_id
            }
            other => panic!("1013: a create that took answered {other:?}"),
        };
        assert!(
            groups
                .group_record(Uuid::nil(), group_id, Some("New Group"))
                .await
                .expect("the seeded store answers a record")
                .is_some(),
            "197: the create the places let through stored its group row"
        );
        assert_eq!(
            places.held(),
            0,
            "and gave its place back when the write returned"
        );
        groups.close().await;
        scratch.dir.assert_removed();
    }

    /// Q759's sixth FIX, the review's verification over the real store: a
    /// circuit that goes away while the create's driver is held in the
    /// founder-name lookup releases that driver — cancelling the account read
    /// behind it — and the three roles and the founder's membership, written by
    /// the durable create before the lookup, remain readable.
    ///
    /// The driver below is the real [`group_create`] over the real seeded store,
    /// with the one read Q759's sixth FIX names held open: [`HeldNames`]'s
    /// account read, which `agent_group_data` reaches through `names.account`
    /// and which `grid.rs`'s `account_name` gives a 30-second timeout on the
    /// configured account service. The drive runs the driver to the point it
    /// parks in that read — past the durable write, which has given the hold up,
    /// and past the (340) — then drops it the way a circuit that went away does.
    /// The store read-back after the drop is the witness that the durable write
    /// survived: the mark the fifth FIX bought protected these rows across the
    /// write, and the sixth releases the driver the moment the write ends rather
    /// than after a reply no viewer will read.
    #[tokio::test]
    async fn a_disconnect_during_the_founder_lookup_leaves_the_roles_and_founder_readable() {
        let (scratch, groups) = seeded(None).await;
        let gate = Arc::new(tokio::sync::Semaphore::new(0));
        let entered = Arc::new(AtomicBool::new(false));
        let released = Arc::new(AtomicBool::new(false));
        let names: Arc<dyn NameSource> = Arc::new(HeldNames {
            gate: Arc::clone(&gate),
            entered: Arc::clone(&entered),
            released: Arc::clone(&released),
        });
        let answer = group_create(
            groups.clone(),
            names,
            frame(),
            MEMBER,
            "New Group".to_owned(),
            settings("The new charter"),
        );
        let SceneAnswer::Parts(mut driver, mut parts, hold) = answer else {
            panic!("a local create answers in parts");
        };
        // Drive the driver until it is held in the founder-name lookup. The
        // durable write runs first and gives the hold up, the (340) goes out,
        // the active-membership read completes, and the account read is entered
        // and parks on a gate that is never granted. The five-millisecond sleep
        // is the re-poll cadence: the store reads yield, and this lets the loop
        // re-check `entered` rather than park on a driver that will not move.
        let mut collected: Vec<SceneResult> = Vec::new();
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                if entered.load(Ordering::SeqCst) {
                    break;
                }
                tokio::select! {
                    part = parts.recv() => match part {
                        Some(result) => collected.push(result),
                        // The driver never closes the channel before the lookup;
                        // this ending means it ended, which the assert below reads.
                        None => break,
                    },
                    _ = &mut driver => break,
                    _ = tokio::time::sleep(Duration::from_millis(5)) => {}
                }
            }
        })
        .await
        .expect("the create's driver reached the founder-name lookup");
        // The (340) is the part the driver sent before the lookup; read anything
        // still buffered so the store read-back below has the group's id.
        while let Ok(result) = parts.try_recv() {
            collected.push(result);
        }
        assert!(
            !collected.is_empty(),
            "the create answered its (340) before the lookup"
        );
        let group_id = match &collected[0] {
            Ok(SceneReply::CreateGroup(reply)) => {
                assert!(reply.success, "1013: a create that took answered false");
                reply.group_id
            }
            other => panic!("1013: a create that took answered {other:?}"),
        };

        // The durable write is over — the hold is given up — and the driver is
        // held in the lookup, not past it. This is the sixth FIX's release point:
        // the hold ends at the write, not at the driver, which is still running.
        let hold = hold.expect("a local create's driver holds writes this region began");
        assert!(
            !hold.holding(),
            "the hold is given up when the durable write ends, before the reply-only reads"
        );
        assert!(
            entered.load(Ordering::SeqCst),
            "the founder-name lookup was entered"
        );
        assert!(
            !released.load(Ordering::SeqCst),
            "the account read is held open, not answered"
        );

        // The circuit goes away. The driver is dropped, and the account read
        // parked inside it is dropped with it — synchronously, since a drop runs
        // no await — which is the cancellation the review names.
        drop(driver);
        assert!(
            released.load(Ordering::SeqCst),
            "the founder-name lookup is cancelled with the driver and not left \
             pending behind it for the account service's 30 seconds"
        );

        // The durable write survived the driver being dropped mid-lookup: the
        // three roles and the founder's membership are readable.
        let roles = groups
            .group_roles(Uuid::nil(), group_id)
            .await
            .expect("the seeded store answers the roles");
        let mut role_names: Vec<&str> = roles.iter().map(|role| role.name.as_str()).collect();
        role_names.sort_unstable();
        assert_eq!(
            role_names,
            ["Everyone", "Officers", "Owners"],
            "199-207: the create stored three roles, readable after the driver \
             was dropped in the lookup"
        );
        let owners = roles
            .iter()
            .find(|role| role.name == "Owners")
            .expect("the Owners role")
            .role_id;
        let mut held: Vec<Uuid> = groups
            .group_role_members(MEMBER, group_id)
            .await
            .expect("the seeded store answers the membership")
            .into_iter()
            .map(|pair| pair.role_id)
            .collect();
        held.sort_unstable();
        assert_eq!(
            held,
            vec![Uuid::nil(), owners],
            "209-212: the founder holds Everyone and Owners, readable after the \
             driver was dropped in the lookup"
        );
        groups.close().await;
        scratch.dir.assert_removed();
    }

    /// Q759's second FIX, its second verification: the 387 and the title reach
    /// the viewer when **only the last read fails**.
    ///
    /// `SendAgentGroupDataUpdate` (1529-1556) has no `try`/`catch`, so 1550's
    /// `SendDataUpdate` and 1552's `GetProfileListedGroupMemberships` fail
    /// independently and in that order: a throw at 1550 prevents 1552 from ever
    /// running, and a throw at 1552 costs the rows and nothing already sent. The
    /// test below is the first half of that pair — the read at 1618 fails and
    /// the reply stands alone — and this is the second: the read at 1618 answers,
    /// the 387 and the title go out, and the rows do not.
    ///
    /// What fails is the `ALL=true` form of `METHOD=GETMEMBERSHIP` (1552),
    /// spoiled the way the test below spoils the other form: a `RESULT` map whose
    /// `GroupID` is not an id, the shape `groups.rs`'s own `an id that is not an
    /// id` row spoils a record with. The two forms are told apart by that key,
    /// which the active membership's request does not carry (`GroupsService.cs`
    /// 228-229 posts it only when the group is not the zero id).
    #[tokio::test]
    async fn the_group_data_reaches_the_viewer_when_only_the_rows_read_fails() {
        let (groups, task) = stub_robust(|body| {
            if body.contains("METHOD=PUTGROUP") {
                format!(
                    "<?xml version=\"1.0\"?><ServerResponse><RESULT type=\"List\"><GroupID>{CREATED}</GroupID></RESULT></ServerResponse>"
                )
            } else if body.contains("ALL=true") {
                "<?xml version=\"1.0\"?><ServerResponse><RESULT type=\"List\"><GroupID>broken</GroupID></RESULT></ServerResponse>"
                    .to_owned()
            } else if body.contains("METHOD=GETMEMBERSHIP") {
                format!(
                    "<?xml version=\"1.0\"?><ServerResponse><RESULT type=\"List\"><GroupID>{CREATED}</GroupID><GroupName>New Group</GroupName><GroupTitle>Owner of New Group</GroupTitle><GroupPowers>8</GroupPowers></RESULT></ServerResponse>"
                )
            } else {
                NO_RECORD.to_owned()
            }
        })
        .await;
        let parts = parts_of(group_create(
            groups,
            names(),
            frame(),
            MEMBER,
            "New Group".to_owned(),
            settings("The new charter"),
        ))
        .await;
        assert_eq!(
            parts.len(),
            2,
            "1550 before 1552: a create whose rows could not be read raised {} \
             part(s), and the 387 was already out",
            parts.len()
        );
        assert!(
            matches!(
                &parts[0],
                Ok(SceneReply::CreateGroup(reply))
                    if reply.group_id == CREATED && reply.success && !reply.group_id.is_nil()
            ),
            "1013: the reply did not come first"
        );
        match &parts[1] {
            Ok(SceneReply::CreateGroupAgentData(agent_data, title)) => {
                assert_eq!(agent_data.active_group_id, CREATED);
                assert_eq!(agent_data.group_name, "New Group");
                assert_eq!(title.as_str(), "Owner of New Group");
            }
            other => panic!("1640-1649: the second part was not the 387 and the title: {other:?}"),
        }
        task.abort();
    }

    /// 1013 before 1016, and the order is the whole of the test: the pin sends
    /// the reply and only then reads the founder's group data, so a read that
    /// fails loses the 387 and not the 340. By then the group is stored and the
    /// charge spent either way, and a refusal would leave the viewer with
    /// silence about a create that took.
    ///
    /// The read that fails is the first of the two `agent_group_update` makes,
    /// and it fails the way a grid whose groups server answers a membership with
    /// an id it cannot parse makes it: a `RESULT` map whose `GroupID` is not an
    /// id, the shape `groups.rs`'s own `an id that is not an id` row spoils a
    /// record with. The create itself is answered by the same stub. The passing
    /// half of the pair runs over no stub at all:
    /// `a_create_that_takes_replies_success_and_carries_the_founder_update` uses
    /// `seeded(None)`'s local connector and reads all three parts, so what the
    /// two runs share is this bridge and these arguments and not the store.
    #[tokio::test]
    async fn a_create_whose_founder_data_cannot_be_read_still_answers_the_reply() {
        let (groups, task) = stub_robust(|body| {
            if body.contains("METHOD=PUTGROUP") {
                format!(
                    "<?xml version=\"1.0\"?><ServerResponse><RESULT type=\"List\"><GroupID>{CREATED}</GroupID></RESULT></ServerResponse>"
                )
            } else if body.contains("METHOD=GETMEMBERSHIP") {
                "<?xml version=\"1.0\"?><ServerResponse><RESULT type=\"List\"><GroupID>broken</GroupID></RESULT></ServerResponse>"
                    .to_owned()
            } else {
                NO_RECORD.to_owned()
            }
        })
        .await;
        let parts = parts_of(group_create(
            groups,
            names(),
            frame(),
            MEMBER,
            "New Group".to_owned(),
            settings("The new charter"),
        ))
        .await;
        assert_eq!(
            parts.len(),
            1,
            "1550 before 1552: a create whose active membership could not be read \
             raised {} part(s), and the pin's 1618 throw prevents 1552 from running",
            parts.len()
        );
        assert!(
            matches!(
                &parts[0],
                Ok(SceneReply::CreateGroup(reply))
                    if reply.group_id == CREATED
                        && reply.success
                        && reply.message == "Group created successfully"
            ),
            "1013: a create that took answered nothing because its founder data could not be read"
        );
        task.abort();
    }

    /// 1019: the service refused the create, and **its own** reason is the
    /// message — not one of the module's. This is the only reply point the
    /// local connector cannot reach with a reason, so the test runs it over the
    /// remote one, where `HandleAddOrUpdateGroup`'s `NullResult` (279-288)
    /// carries the text back.
    #[tokio::test]
    async fn the_service_reason_is_the_message_when_the_service_refuses() {
        let (groups, task) = stub_robust(|body| {
            if body.contains("METHOD=PUTGROUP") {
                refused_with("A group with that name already exists")
            } else {
                NO_RECORD.to_owned()
            }
        })
        .await;
        let parts = parts_of(group_create(
            groups,
            names(),
            frame(),
            MEMBER,
            "East".to_owned(),
            settings("A charter"),
        ))
        .await;
        assert_eq!(
            parts.len(),
            1,
            "1019: a create the service refused raised {} part(s) and the module sends the reply and stops",
            parts.len()
        );
        assert!(
            matches!(
                &parts[0],
                Ok(SceneReply::CreateGroup(reply))
                    if reply.group_id.is_nil()
                        && !reply.success
                        && reply.message == "A group with that name already exists"
            ),
            "1019: a refusal from the service answered something other than its reason"
        );
        task.abort();
    }

    /// `GroupsModule.UpdateGroupInfo` (949-958) over the store, **read back**.
    ///
    /// Q759's fourth FIX. The form this replaces asserted the bool the bridge
    /// answered and then deleted the database, which checks nothing about the
    /// update: the local connector's true is unconditional
    /// (`groups.rs` 2636-2651, mirroring `GroupsServiceLocalConnectorModule.cs`
    /// 152-157, which sets `reason` empty and returns the wrapper's bool
    /// whatever the service did), so a bridge that sent an empty charter
    /// answered `Applied` exactly as one that sent the charter did. The review
    /// measured it: replacing the submitted charter at the `update_group` call
    /// with `""` left all eight tests in this file green.
    ///
    /// Two read-backs, because `GroupsService.UpdateGroup` (232-246) separates
    /// the settings into two halves by their own ability and writes each only
    /// under its own: `identity` is `ChangeIdentity` and carries the charter,
    /// the listing, the insignia and the two publish flags, and `enrollment` is
    /// `ChangeOptions` and carries the fee and the enrollment. East's `Everyone`
    /// role powers are 8 (`fixtures/group-memberships/seed.sql` 7), which is
    /// `ChangeOptions` and nothing else, so a member of East may change the fee
    /// and not the charter; East's owners role answers every bit
    /// (`GroupRules.OwnerRoleOf`, 153-158), so its owner may change both. Both
    /// updates answer `Applied` — the local connector's true is the pin's own —
    /// and only the record tells them apart, which is why the record is what is
    /// read.
    #[tokio::test]
    async fn an_update_stores_the_half_the_requester_may_change_and_nothing_beyond_it() {
        let (scratch, groups) = seeded(None).await;
        let before = record(&groups, EAST).await;
        assert_ne!(
            before.charter, "An updated charter",
            "the seed already holds the charter this test submits"
        );

        // The owner holds East's owners role, so `identity` is true and the
        // charter is one of the fields it writes (236-246).
        let answer = group_update(groups.clone(), OWNER, EAST, settings("An updated charter"));
        assert!(
            matches!(answer.reply().await, Ok(SceneReply::Applied)),
            "955-956: an update that took answered something a packet would use"
        );
        assert_eq!(
            record(&groups, EAST).await.charter,
            "An updated charter",
            "955: the owner's update did not store the charter it submitted"
        );

        // The same call from a member of East, whose two roles carry
        // `ChangeOptions` and bit 25 and not `ChangeIdentity`. The bridge
        // answers the same `Applied`, the local connector's true being
        // unconditional, and the record separates the two halves in one call:
        // the fee is the member's to write (244-245) and the charter is not
        // (236-243).
        let mut submitted = settings("A member's charter");
        submitted.membership_fee = 125;
        let answer = group_update(groups.clone(), MEMBER, EAST, submitted);
        assert!(
            matches!(answer.reply().await, Ok(SceneReply::Applied)),
            "955: a member's update answered something other than the local connector's true"
        );
        let after = record(&groups, EAST).await;
        assert_eq!(
            after.charter, "An updated charter",
            "232-246: a member without ChangeIdentity overwrote the charter"
        );
        assert_eq!(
            after.membership_fee, 125,
            "244-245: the enrollment half a member may change did not store, so \
             `may_change_group`'s two halves are not the pin's split"
        );
        groups.close().await;
        scratch.dir.assert_removed();
    }

    /// `GroupsModule.UpdateGroupInfo` (949-958)'s false arm: an update that did
    /// not take raises an alert whose text is **empty**, because neither
    /// connector ever assigns the out `reason` — the local module sets it empty
    /// around an unconditional true (`GroupsServiceLocalConnectorModule.cs`
    /// 152-158) and the remote one around the wrapper's bool
    /// (`GroupsServiceRemoteConnectorModule.cs` 171-179). The arm is the remote
    /// one's alone: the local module answers true whatever the service did.
    #[tokio::test]
    async fn an_update_that_did_not_take_alerts_empty() {
        // The remote connector's two halves, in the order they fail. A
        // zero-length reply is `MakeRequest`'s null
        // (`GroupsServiceRemoteConnector.cs` 720-721), and the wrapper turns a
        // null delegate result into `false` (`RemoteConnectorCacheWrapper.cs`
        // 170-171) without ever reaching the row.
        let (groups, task) = stub_robust(|_| String::new()).await;
        let answer = group_update(groups, MEMBER, EAST, settings("An updated charter"));
        assert!(
            matches!(
                answer.reply().await,
                Ok(SceneReply::UpdateGroup(text)) if text.is_empty()
            ),
            "957: an update that did not take raised an alert with text in it"
        );
        task.abort();
    }

    /// `GroupsModule.SetGroupAcceptNotices` (960-966): the two flags stored
    /// through `SetAgentAcceptNotices` and `SetAgentListInProfile`, and **no
    /// packet** — the method sends nothing, so the answer is
    /// [`SceneReply::Applied`]. The read-back is what shows the store took
    /// them, as the method reads no reply. The middle call drives the two flags
    /// apart, and that call is the only one of the three that can tell one from
    /// the other: both ends carry them equal, so a bridge that swapped the two
    /// arguments would answer the same rows for all three.
    #[tokio::test]
    async fn the_accept_notices_flags_are_stored_and_send_no_packet() {
        let (scratch, groups) = seeded(None).await;
        let answer = group_accept_notices(groups.clone(), MEMBER, EAST, true, true);
        assert!(
            matches!(answer.reply().await, Ok(SceneReply::Applied)),
            "966: the accept-notices request answered a packet"
        );
        let rows = groups
            .agent_group_memberships(MEMBER, MEMBER)
            .await
            .unwrap();
        let east = rows
            .iter()
            .find(|row| row.group_id == EAST)
            .expect("the seeded membership was not read back");
        assert!(east.accept_notices);
        assert!(east.list_in_profile);

        // And the two flags driven apart. This is the only shape in the test
        // that tells them: the call above and the one below carry them equal,
        // and so do the recording's two symmetric cases, so a bridge that
        // swapped the two arguments would answer the same rows for every one.
        // The second assertion is the one that fails on a swap, and
        // `accept-notices-on-list-off` in the recording is this pair's bytes.
        let answer = group_accept_notices(groups.clone(), MEMBER, EAST, true, false);
        assert!(matches!(answer.reply().await, Ok(SceneReply::Applied)));
        let rows = groups
            .agent_group_memberships(MEMBER, MEMBER)
            .await
            .unwrap();
        let east = rows
            .iter()
            .find(|row| row.group_id == EAST)
            .expect("the seeded membership was not read back");
        assert!(east.accept_notices, "the accept flag did not store");
        assert!(
            !east.list_in_profile,
            "the profile flag stored the accept flag's value"
        );

        // And back off again, the same call with both flags false.
        let answer = group_accept_notices(groups.clone(), MEMBER, EAST, false, false);
        assert!(matches!(answer.reply().await, Ok(SceneReply::Applied)));
        let rows = groups
            .agent_group_memberships(MEMBER, MEMBER)
            .await
            .unwrap();
        let east = rows
            .iter()
            .find(|row| row.group_id == EAST)
            .expect("the seeded membership was not read back");
        assert!(!east.accept_notices);
        assert!(!east.list_in_profile);
        groups.close().await;
        scratch.dir.assert_removed();
    }

    /// Q762: the (366) arm hands this bridge the connector, the circuit's agent
    /// and the packet's group, in that order.
    ///
    /// A source-structure witness of that arm and of nothing inside this file.
    /// The three needles that used to read this file's own source were satisfied
    /// by the assertion text that read them: `include_str!` of a file sees the
    /// test module inside it, so a needle spelled out in an `assert!` in that
    /// module is always found in the haystack. Reversing the bridge's two
    /// arguments at 182 — `group_members(group, agent)` — was measured against
    /// both bridge tests and both stayed green, which is the vacuity this
    /// replacement answers. The arm's needle is not self-referential: its
    /// haystack is `circuit_dispatch.rs`, a different file, and a deleted or
    /// reordered argument there takes it down.
    ///
    /// What is left inside this file is carried behaviourally by
    /// `the_members_bridge_answers_the_group_the_packet_named` in the binary's
    /// own test module, which runs the registered bridge over the seeded store
    /// with two distinct ids and reddens on that same reversal. It is the only
    /// stronger witness this bridge has: the registered branch needs a connector
    /// that answers, the library's HTTP stub is not compiled into this target,
    /// and the region's real store needs the sqlite enrolment the binary's tests
    /// build.
    #[test]
    fn the_members_arm_passes_the_packet_s_group_as_its_third_argument() {
        let dispatch: String = include_str!("circuit_dispatch.rs")
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();

        assert!(
            dispatch.contains(
                "ifletSceneCall::GroupMembers(group)=call\
                 {returngroup_members(groups.clone(),agent,group);}"
            ),
            "the (366) arm must post the packet's own group as the bridge's third \
             argument, beside the connector and the circuit's agent, or the region \
             answers the member list of another group"
        );
    }

    /// Q763: the (371) and (373) arms hand this bridge the connector, the
    /// circuit's agent and the packet's group, in that order, as the (366) arm
    /// does.
    ///
    /// The same witness for the same reason, in the same non-self-referential
    /// file: reversing either bridge's arguments at `group_role_data` (233) or
    /// `group_role_members` (281) — `group_role_data(group, agent)` — asks the
    /// connector for the roles of the group whose id is the requester's uuid,
    /// which no row of the seed names, and both doors then answer an empty list.
    /// The (371) still sends one (372) with `RoleCount` zero (12003), so the
    /// viewer's panel reads no roles rather than the group's; the (373) sends no
    /// (374) at all, because 12036's `while` never runs on an empty list. Neither
    /// is an error the viewer can see, which is what makes the argument order worth
    /// a needle of its own beside the two seeded-store tests in the binary.
    #[test]
    fn the_two_role_arms_pass_the_packet_s_group_as_their_third_argument() {
        let dispatch: String = include_str!("circuit_dispatch.rs")
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();

        assert!(
            dispatch.contains(
                "ifletSceneCall::GroupRoleData(group)=call\
                 {returngroup_role_data(groups.clone(),agent,group);}"
            ),
            "the (371) arm must post the packet's own group as the bridge's third \
             argument, beside the connector and the circuit's agent, or the region \
             answers the role list of another group"
        );
        assert!(
            dispatch.contains(
                "ifletSceneCall::GroupRoleMembers(group)=call\
                 {returngroup_role_members(groups.clone(),agent,group);}"
            ),
            "the (373) arm must post the packet's own group as the bridge's third \
             argument, beside the connector and the circuit's agent, or the region \
             answers the pair list of another group and sends no (374) at all"
        );
    }

    /// A region with no groups connector answers the (366) with no group and no
    /// packet, as `HandleGroupMembersRequest`'s null-module return
    /// (`LLClientView.cs` 11943-11944) does. The one part of this bridge a test
    /// can run without a connector: [`GroupsClient::default`] registers none, and
    /// the guard answers `Missing` rather than the empty list an unopened client's
    /// own `group_members` would hand back, so the viewer sends no (367) at all
    /// (11952).
    #[tokio::test]
    async fn a_region_with_no_connector_answers_missing_for_the_members_request() {
        let answer = group_members(GroupsClient::default(), requesting(), asked());
        assert!(!answer.refused(), "the frame took the post");
        let reply = answer.reply().await;
        assert!(
            matches!(reply, Ok(SceneReply::Missing)),
            "an unregistered connector answers no group and not an empty list: {reply:?}"
        );
    }

    /// The same guard for the two Q763 doors, and the one part of them a test can
    /// run without a connector. `HandleGroupRoleDataRequest` returns at
    /// `LLClientView.cs` 11989-11990 and `HandleGroupRoleMembersRequest` at
    /// 12026-12027 when the module is null, so a region with no groups connector
    /// answers `Missing` for either and the circuit sends no (372) and no (374).
    /// An unopened client's own `group_roles` and `group_role_members` would hand
    /// back empty lists instead — which for the (371) sends a (372) with
    /// `RoleCount` zero and, for the (373), sends nothing — so the guard is what
    /// keeps the two doors off the wire in the one case the pin refuses.
    #[tokio::test]
    async fn a_region_with_no_connector_answers_missing_for_the_two_role_requests() {
        for answer in [
            group_role_data(GroupsClient::default(), requesting(), asked()),
            group_role_members(GroupsClient::default(), requesting(), asked()),
        ] {
            assert!(!answer.refused(), "the frame took the post");
            let reply = answer.reply().await;
            assert!(
                matches!(reply, Ok(SceneReply::Missing)),
                "an unregistered connector answers no group and not an empty list: \
                 {reply:?}"
            );
        }
    }

    fn requesting() -> Uuid {
        Uuid::from_u128(0x762)
    }

    fn asked() -> Uuid {
        Uuid::from_u128(0x366)
    }
}
