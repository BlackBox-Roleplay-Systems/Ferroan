// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The groups bridge: the seven group requests the circuit posts — the (368)
//! activate, the (237) names, the (366) members, the (371) role data, the (373)
//! role members, the (375) titles and the (351) profile — each one answered from
//! the group connector and not from the frame, as `GroupsModule` answers them
//! (`Addons/OpenSim.Addons.Groups/GroupsModule.cs`
//! 323, 788-799, 804-826, 828-845, 866-873, 875-889 and 891-924 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`).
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
//! which route every request this file answers.

use super::*;
use ferroan_client::{
    SceneGroupMember, SceneGroupMembership, SceneGroupProfile, SceneGroupRole,
    SceneGroupRoleMember, SceneGroupTitle, SceneGroupUpdate,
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
        let rows = match groups.agent_group_memberships(agent, agent).await {
            Ok(rows) => rows,
            Err(error) => {
                tracing::error!("ferroan-region: group membership rows lookup failed: {error}");
                return Err(SceneRefused);
            }
        };
        Ok(SceneReply::GroupUpdate(SceneGroupUpdate {
            agent_data: SceneAgentData {
                first_name: name.first,
                last_name: name.last,
                group_title: group_title.clone(),
                group_name,
                active_group_id,
                group_powers,
            },
            title: group_title,
            memberships: rows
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
                })
                .collect(),
        }))
    })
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

#[cfg(test)]
mod tests {
    use super::*;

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
