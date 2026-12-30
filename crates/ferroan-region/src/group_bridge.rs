// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The groups bridge: the four group requests the circuit posts — the (368)
//! activate, the (237) names, the (351) profile and the (375) titles — each one
//! answered from the group connector and not from the frame, as
//! `GroupsModule` answers them (`Addons/OpenSim.Addons.Groups/GroupsModule.cs`
//! 323, 788-799, 803-826 and 891-924 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), and the fifth read Q451's review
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
//! call sites are the four `if let` arms in `dispatch_circuits`'s login-scene
//! closure and the four match arms in `scene_call_with_address`, and the fifth is
//! that closure's `SceneCall::Arrive` seat, which reads
//! [`arrival_active_group`] off its own thread and rides the group into the
//! arrival post instead of answering one.

use super::*;
use ferroan_client::{SceneGroupMembership, SceneGroupProfile, SceneGroupTitle, SceneGroupUpdate};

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
/// Divergence: the pin's `HandleUUIDGroupNameRequest` (8967-8981) drops the
/// whole request when the client's presence is null, deleted, or in transit and
/// not in local transit. Ferroan's frame carries no transit or deleted flag for
/// this path to read, so a seated viewer's names are answered whatever the
/// crossing state; `docs/found/Q758.md` records it.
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

/// `GroupsModule.GroupTitlesRequest` (803-826) for one (375): the roles the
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
