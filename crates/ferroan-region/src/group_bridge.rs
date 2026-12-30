// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The groups bridge: the seven group requests the circuit posts — the (368)
//! activate, the (237) names, the (351) profile, the (375) titles and Q759's
//! three writes, the (339) create, the (341) update and the (370) accept-notices
//! flags — each one answered from the group connector and not from the frame, as
//! `GroupsModule` answers them (`Addons/OpenSim.Addons.Groups/GroupsModule.cs`
//! 323, 788-799, 804-826, 891-924, 949-958, 960-966 and 968-1022 at Pin10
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
//! call sites are the seven `if let` arms in `dispatch_circuits`'s login-scene
//! closure and the seven match arms in `scene_call_with_address`.

use super::*;
use ferroan_client::{
    SceneGroupMembership, SceneGroupProfile, SceneGroupReply, SceneGroupSettings, SceneGroupTitle,
    SceneGroupUpdate,
};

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
async fn agent_group_update(
    groups: GroupsClient,
    names: Arc<dyn NameSource>,
    agent: Uuid,
) -> Result<SceneGroupUpdate, SceneRefused> {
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
    Ok(SceneGroupUpdate {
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
/// Divergence: the pin reads the requester's level off the scene presence
/// (`TryGetScenePresence` at 981) and skips the test when there is none.
/// Ferroan reads the same number off the staff gate the frame's parcel element
/// holds — `install_agent_rules` in the region's `main.rs` is what feeds
/// `GodController.UserLevel` — and applies the test whether or not the frame
/// holds a presence, reading a missing level as the 0 a missing account stores.
/// The gate is a permission check, so the difference refuses where the pin would
/// allow and never the reverse; at the shipped `LevelGroupCreate` of 0 both admit
/// everyone. `docs/found/Q759.md` records it.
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
    SceneAnswer::wait(async move {
        let existing = match groups.group_record(agent, Uuid::nil(), Some(&name)).await {
            Ok(existing) => existing,
            Err(error) => {
                tracing::error!("ferroan-region: group name lookup failed: {error}");
                return Err(SceneRefused);
            }
        };
        if existing.is_some() {
            return Ok(SceneReply::CreateGroup(SceneGroupReply {
                group_id: Uuid::nil(),
                success: false,
                message: "A group with the same name already exists.".to_string(),
                update: None,
            }));
        }
        let level = frame
            .parcels()
            .and_then(|parcels| parcels.user_level(agent));
        let required = groups.level_group_create();
        if level.unwrap_or(0) < required {
            return Ok(SceneReply::CreateGroup(SceneGroupReply {
                group_id: Uuid::nil(),
                success: false,
                message: format!(
                    "Insufficient permissions to create a group. Requires level {required}"
                ),
                update: None,
            }));
        }
        let (group_id, reason) = match groups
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
            .await
        {
            Ok(created) => created,
            Err(error) => {
                tracing::error!("ferroan-region: group create failed: {error}");
                return Err(SceneRefused);
            }
        };
        if group_id.is_nil() {
            // 1019: the service refused, and its own reason is the message.
            // On a remote connector that reason is text from the grid, which the
            // circuit cuts to the (340)'s field width and reports.
            return Ok(SceneReply::CreateGroup(SceneGroupReply {
                group_id,
                success: false,
                message: reason,
                update: None,
            }));
        }
        // 1013: the reply, then 1016 the founder's group data. The pin sends
        // the 340 *before* it reads the data, so a read that fails loses the
        // 387 and not the reply: the group is stored and the charge spent by
        // then either way, and refusing here would leave the viewer with
        // silence about a create that took. `agent_group_update` has already
        // logged the cause, so what is logged here is the consequence.
        let update = match agent_group_update(groups, names, agent).await {
            Ok(update) => Some(Box::new(update)),
            Err(SceneRefused) => {
                tracing::warn!(
                    "ferroan-region: a create took but its founder's group data could not be read, so no 387 follows the 340"
                );
                None
            }
        };
        Ok(SceneReply::CreateGroup(SceneGroupReply {
            group_id,
            success: true,
            message: "Group created successfully".to_string(),
            update,
        }))
    })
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
/// a spawned task, as the registration at 8688 does, and so a failed store is
/// logged rather than swallowed.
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
    use ferroan_client::NameFuture;
    use ferroan_config::Config;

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

    /// A frame with no parcel map, so `parcels()` is `None` and `group_create`
    /// reads the level as zero — the level an agent the region knows nothing
    /// about holds. `GodController.UserLevel` feeds the real map from
    /// `main.rs` 330; the frame's parcel field is private and assigned only
    /// inside it, so no test outside `ferroan-scene` can raise it.
    fn frame() -> Arc<ferroan_scene::TerrainFrame> {
        Arc::new(ferroan_scene::TerrainFrame::start_without_map().unwrap())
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
        let answer = group_create(
            groups,
            names(),
            frame(),
            OWNER,
            "East".to_owned(),
            settings("A charter"),
        );
        assert!(
            matches!(
                answer.reply().await,
                Ok(SceneReply::CreateGroup(reply))
                    if reply.group_id.is_nil()
                        && !reply.success
                        && reply.message == "A group with the same name already exists."
                        && reply.update.is_none()
            ),
            "974: a taken name answered something other than the module's refusal"
        );
        scratch.dir.assert_removed();
    }

    /// 985-987: the requester's staff level against `m_levelGroupCreate`. The
    /// frame carries no parcel map, so the level reads zero and a gate of five
    /// refuses; the text is `String.Format`'s with the configured level in it.
    #[tokio::test]
    async fn a_level_below_the_configured_gate_is_refused_with_the_gate_in_the_text() {
        // The first store stays open behind the second: the client holds a
        // pool on the file, and a `TempDir` dropped mid-test takes it away.
        let (_scratch, groups) = seeded(Some("5")).await;
        assert_eq!(groups.level_group_create(), 5);
        let answer = group_create(
            groups,
            names(),
            frame(),
            OWNER,
            "New Group".to_owned(),
            settings("A charter"),
        );
        assert!(
            matches!(
                answer.reply().await,
                Ok(SceneReply::CreateGroup(reply))
                    if reply.group_id.is_nil()
                        && !reply.success
                        && reply.message
                            == "Insufficient permissions to create a group. Requires level 5"
                        && reply.update.is_none()
            ),
            "985-987: a level below the gate answered something other than the refusal"
        );
        // The gate is the shipped zero, and with it every level passes: the
        // same request reaches the service and creates the group.
        let (scratch, groups) = seeded(None).await;
        assert_eq!(groups.level_group_create(), 0);
        let answer = group_create(
            groups,
            names(),
            frame(),
            OWNER,
            "New Group".to_owned(),
            settings("A charter"),
        );
        assert!(
            matches!(
                answer.reply().await,
                Ok(SceneReply::CreateGroup(reply)) if reply.success && !reply.group_id.is_nil()
            ),
            "the shipped gate of zero refused a create it should have allowed"
        );
        scratch.dir.assert_removed();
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
        let answer = group_create(
            groups,
            names(),
            frame(),
            MEMBER,
            "New Group".to_owned(),
            settings("The new charter"),
        );
        let (group_id, update) = match answer.reply().await {
            Ok(SceneReply::CreateGroup(reply)) => {
                assert!(!reply.group_id.is_nil(), "1013: the create answered no id");
                assert!(reply.success, "1013: a create that took answered false");
                assert_eq!(reply.message, "Group created successfully");
                (
                    reply.group_id,
                    reply
                        .update
                        .expect("1016: no group data followed the create"),
                )
            }
            other => panic!("1013: a create that took answered {other:?}"),
        };
        assert_eq!(update.agent_data.active_group_id, group_id);
        assert_eq!(update.agent_data.group_name, "New Group");
        // The title is the selected role's (789 and 804-805): 211 stores the
        // Owners role as the membership's and 212 returns at 974-975 without
        // changing it, so the title is 208's `"Owner of " + name`. The role's
        // description, `Owners of the group`, is the adjacent argument and is
        // not what the 387 carries.
        assert_eq!(update.agent_data.group_title, "Owner of New Group");
        assert_eq!(update.title, update.agent_data.group_title);
        // The name source knows nobody, so 1634-1638's fallback is what the
        // 387 carries.
        assert_eq!(update.agent_data.first_name, "Unknown");
        assert_eq!(update.agent_data.last_name, "Unknown");
        let mut rows: Vec<&str> = update
            .memberships
            .iter()
            .map(|row| row.group_name.as_str())
            .collect();
        rows.sort_unstable();
        assert_eq!(rows, ["East", "New Group", "West"]);
        scratch.dir.assert_removed();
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
    /// record with. The create itself is answered by the same stub. The test
    /// above is not: it runs over `seeded(None)`'s local connector, so what the
    /// two share is this bridge and these arguments and not the store, and no
    /// stub run in this file answers a create's membership readably.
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
        let answer = group_create(
            groups,
            names(),
            frame(),
            MEMBER,
            "New Group".to_owned(),
            settings("The new charter"),
        );
        assert!(
            matches!(
                answer.reply().await,
                Ok(SceneReply::CreateGroup(reply))
                    if reply.group_id == CREATED
                        && reply.success
                        && reply.message == "Group created successfully"
                        && reply.update.is_none()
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
        let answer = group_create(
            groups,
            names(),
            frame(),
            MEMBER,
            "East".to_owned(),
            settings("A charter"),
        );
        assert!(
            matches!(
                answer.reply().await,
                Ok(SceneReply::CreateGroup(reply))
                    if reply.group_id.is_nil()
                        && !reply.success
                        && reply.message == "A group with that name already exists"
                        && reply.update.is_none()
            ),
            "1019: a refusal from the service answered something other than its reason"
        );
        task.abort();
    }

    /// `GroupsModule.UpdateGroupInfo` (949-958): an update that took answers
    /// and sends nothing, and one that did not raises an alert whose text is
    /// empty, because neither connector ever assigns the out `reason` — the
    /// local module sets it empty around an unconditional true
    /// (`GroupsServiceLocalConnectorModule.cs` 152-158) and the remote one
    /// around the wrapper's bool (`GroupsServiceRemoteConnectorModule.cs`
    /// 171-179). The false arm is the remote one's alone: the local module
    /// answers true whatever the service did.
    #[tokio::test]
    async fn an_update_that_took_sends_nothing_and_one_that_did_not_alerts_empty() {
        let (scratch, groups) = seeded(None).await;
        let answer = group_update(groups, OWNER, EAST, settings("An updated charter"));
        assert!(
            matches!(answer.reply().await, Ok(SceneReply::Applied)),
            "955-956: an update that took answered something a packet would use"
        );
        scratch.dir.assert_removed();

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
        scratch.dir.assert_removed();
    }
}
