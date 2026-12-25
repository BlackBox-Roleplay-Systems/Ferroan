// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `cargo xtask live owner-lookups` proves the region's owner lookups against
//! the pinned Robust services: `getaccount`, Groups V2 `GETGROUP` (remote and
//! the same SQLite row), `getuserforalias` on MySQL, and — in the
//! `groups-connector` phase Q748 adds and Q750 extends — the fourteen
//! region-side group calls over one SQLite file with the pinned Robust
//! answering the Remote connector and the in-process service answering the
//! Local one, so the two connectors' agreement is measured and the two places
//! the pin's own connectors disagree are measured too. Q750's five are the ban
//! list, the ban and its lift, the notice write and the two notice reads, and
//! the ban's two side effects — the withdrawn invitation and the membership
//! that stays — are read off the same file with the `sqlite3` the phase seeds
//! with. Response bodies stay in the scratch run. They are not republished.

#[cfg(not(target_os = "linux"))]
pub(crate) fn run() -> Result<String, String> {
    Err("the owner-lookups live comparison requires the Linux live build".into())
}

#[cfg(target_os = "linux")]
pub(crate) fn run() -> Result<String, String> {
    use std::thread;
    use std::time::Duration;

    let _state = crate::grid_state::claim()?;
    if !crate::live::grid_server_binary().is_file() {
        return Err("run cargo xtask live build first".to_string());
    }
    let run = crate::live::scratch_run().join(format!("owner-lookups-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&run).map_err(|error| error.to_string())?;
    accounts(&run)?;
    thread::sleep(Duration::from_secs(1));
    groups(&run)?;
    thread::sleep(Duration::from_secs(1));
    groups_connector(&run)?;
    thread::sleep(Duration::from_secs(1));
    alias(&run)?;
    Ok(format!(
        "owner-lookups: account, group, groups connector and alias match Pin9; replies in {}",
        run.display()
    ))
}

#[cfg(target_os = "linux")]
fn accounts(run: &std::path::Path) -> Result<(), String> {
    use std::fs;
    use uuid::Uuid;

    const KNOWN: &str = "11111111-1111-4111-8111-111111111111";
    const OTHER_SCOPE: &str = "22222222-2222-4222-8222-222222222222";
    const UNKNOWN: &str = "33333333-3333-4333-8333-333333333333";

    let db = run.join("UserAccount.db");
    fs::copy(
        crate::repo_root().join("fixtures/db/sqlite/UserAccount.db"),
        &db,
    )
    .map_err(|error| format!("could not copy the account store: {error}"))?;
    let port = crate::ports::alloc_dynamic()?;
    let mut server = start_robust(run, "accounts", &account_ini(port, &db)?)?;
    crate::assets::wait_service(
        &mut server,
        "accounts",
        port,
        &run.join("accounts-robust.log"),
    )?;
    create_account(port, KNOWN)?;
    let capture = run.join("accounts.cap");
    let (front, proxies) = proxy(port, &capture)?;
    let front = front.port();
    let known = Uuid::parse_str(KNOWN).map_err(|error| error.to_string())?;
    let other = Uuid::parse_str(OTHER_SCOPE).map_err(|error| error.to_string())?;
    let unknown = Uuid::parse_str(UNKNOWN).map_err(|error| error.to_string())?;
    let uri = format!("http://127.0.0.1:{front}");
    proxies.block_on(async {
        let nil = Uuid::nil();
        if !ferroan_region::grid::user_exists(&uri, nil, known).await {
            return Err("nil-scope account was missing".to_string());
        }
        if !ferroan_region::grid::user_exists(&uri, other, known).await {
            return Err("other-scope account did not fall back to the zero scope".to_string());
        }
        if ferroan_region::grid::user_exists(&uri, nil, unknown).await {
            return Err("an unknown account was reported present".to_string());
        }
        if ferroan_region::grid::user_exists(&uri, nil, nil).await {
            return Err("the zero agent was reported present".to_string());
        }
        Ok(())
    })?;
    proxies.finish()?;
    drop(server);
    let rows = exchanges(&capture)?;
    if rows.len() != 3 {
        return Err(format!(
            "account lookups sent {} requests; the zero agent sends none",
            rows.len()
        ));
    }
    let forms = [
        account_form(Uuid::nil(), known),
        account_form(other, known),
        account_form(Uuid::nil(), unknown),
    ];
    for (index, form) in forms.iter().enumerate() {
        expect_request(&rows[index], "POST /accounts HTTP/", form)?;
    }
    expect_mapped(&rows[0].2, "result", Some(KNOWN))?;
    expect_mapped(&rows[1].2, "result", Some(KNOWN))?;
    expect_mapped(&rows[2].2, "result", None)?;
    fs::write(run.join("account-known.xml"), &rows[0].2).map_err(|error| error.to_string())?;
    fs::write(run.join("account-scope.xml"), &rows[1].2).map_err(|error| error.to_string())?;
    fs::write(run.join("account-missing.xml"), &rows[2].2).map_err(|error| error.to_string())?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn create_account(port: u16, known: &str) -> Result<(), String> {
    let started = std::time::Instant::now();
    let form = format!(
        "METHOD=createuser&FirstName=Owner&LastName=Lookup&Password=harness-password&Email=owner-lookup@example.com&PrincipalID={known}"
    );
    loop {
        let created = post_form(port, "/accounts", &form)?;
        let failed = created.body.windows(7).any(|window| window == b"Failure");
        let named = created
            .body
            .windows(known.len())
            .any(|window| window == known.as_bytes());
        if created.status == 200 && !failed && named {
            return Ok(());
        }
        if started.elapsed() > std::time::Duration::from_secs(30) {
            return Err("createuser did not return the account".to_string());
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

#[cfg(target_os = "linux")]
fn account_form(scope: uuid::Uuid, user: uuid::Uuid) -> String {
    format!("VERSIONMIN=1&VERSIONMAX=1&METHOD=getaccount&ScopeID={scope}&UserID={user}")
}

#[cfg(target_os = "linux")]
fn account_ini(port: u16, db: &std::path::Path) -> Result<String, String> {
    let db = db.to_str().ok_or("account database path is not utf-8")?;
    Ok(format!(
        "[Const]\nBaseHostname=127.0.0.1\nPrivatePort={port}\nPublicPort={port}\n\
         [Startup]\nRegistryLocation=.\nConsoleHistoryFileEnabled=false\n\
         EnableRobustSelfsignedCertSupport=false\n\
         [Network]\nport={port}\nbind_ip_address=127.0.0.1\n\
         [ServiceList]\nUserAccountServiceConnector={port}/OpenSim.Server.Handlers.dll:UserAccountServiceConnector\n\
         [DatabaseService]\nStorageProvider=OpenSim.Data.SQLite.dll\n\
         ConnectionString=\"Data Source={db};Version=3;\"\n\
         [UserAccountService]\n\
         LocalServiceModule=OpenSim.Services.UserAccountService.dll:UserAccountService\n\
         StorageProvider=OpenSim.Data.SQLite.dll\n\
         ConnectionString=\"Data Source={db};Version=3;\"\n\
         AllowCreateUser=true\nAllowSetAccount=true\n"
    ))
}

#[cfg(target_os = "linux")]
fn groups(run: &std::path::Path) -> Result<(), String> {
    use ferroan_config::Config;
    use ferroan_region::groups::GroupsClient;
    use std::fs;
    use std::process::Command;
    use uuid::Uuid;

    let fixture = crate::repo_root().join("fixtures");
    let db = run.join("groups.db");
    fs::copy(fixture.join("db/sqlite/os_groups_Store.db"), &db)
        .map_err(|error| error.to_string())?;
    let seed = fs::File::open(fixture.join("group-memberships/seed.sql"))
        .map_err(|error| error.to_string())?;
    if !Command::new("sqlite3")
        .arg("-bail")
        .arg(&db)
        .stdin(seed)
        .status()
        .map_err(|error| error.to_string())?
        .success()
    {
        return Err("could not seed the groups store".to_string());
    }
    let port = crate::ports::alloc_dynamic()?;
    let db_text = db.to_str().ok_or("groups database path is not utf-8")?;
    let ini = format!(
        "[Const]\nBaseHostname=127.0.0.1\nPrivatePort={port}\nPublicPort={port}\n\
         [Startup]\nRegistryLocation=.\nConsoleHistoryFileEnabled=false\n\
         EnableRobustSelfsignedCertSupport=false\n\
         [Network]\nport={port}\nbind_ip_address=127.0.0.1\n\
         [ServiceList]\nGroupsServiceConnector={port}/OpenSim.Addons.Groups.dll:GroupsServiceRobustConnector\n\
         [DatabaseService]\nStorageProvider=OpenSim.Data.SQLite.dll\n\
         ConnectionString=\"URI=file:{db_text}\"\n"
    );
    let mut server = start_robust(run, "groups", &ini)?;
    crate::assets::wait_service(&mut server, "groups", port, &run.join("groups-robust.log"))?;
    let east_form = format!(
        "GroupID={}&RequestingAgentID={}&METHOD=GETGROUP",
        Uuid::from_u128(10),
        Uuid::nil()
    );
    wait_direct(
        port,
        "/groups",
        &east_form,
        &Uuid::from_u128(10).to_string(),
    )?;
    let capture = run.join("groups.cap");
    let (front, proxies) = proxy(port, &capture)?;
    let remote = groups_remote(front.port())?;
    let east = Uuid::from_u128(10);
    let west = Uuid::from_u128(11);
    let missing = Uuid::from_u128(99);
    proxies.block_on(async {
        // The local read opens the service (Q747's two-phase open), past the
        // pinned Robust's `wait_service` above: its own config inherits
        // `[DatabaseService]` for both stores, so this file already carries
        // the migrated `GridUserStore` table the second pool opens on.
        let local = groups_local(db_text).await?;
        if !remote.group_exists(east).await {
            return Err("East has no group record".to_string());
        }
        if !remote.group_exists(west).await {
            return Err("West has no group record".to_string());
        }
        if remote.group_exists(missing).await {
            return Err("a missing group was reported present".to_string());
        }
        if remote.group_exists(Uuid::nil()).await {
            return Err("the zero group was reported present".to_string());
        }
        if !local.group_exists(east).await || !local.group_exists(west).await {
            return Err("the local groups connector missed a seeded row".to_string());
        }
        if local.group_exists(missing).await || local.group_exists(Uuid::nil()).await {
            return Err("the local groups connector reported a group that has no row".to_string());
        }
        if GroupsClient::from_config(&Config::parse("").map_err(|error| error.to_string())?)
            .map_err(|error| error.to_string())?
            .group_exists(east)
            .await
        {
            return Err("a region with no groups module reported a group".to_string());
        }
        local.close().await;
        Ok(())
    })?;
    proxies.finish()?;
    drop(server);
    let rows = exchanges(&capture)?;
    if rows.len() != 3 {
        return Err(format!(
            "group lookups sent {} requests; the zero id sends none",
            rows.len()
        ));
    }
    for (index, id) in [east, west, missing].into_iter().enumerate() {
        expect_request(
            &rows[index],
            "POST /groups HTTP/",
            &format!(
                "GroupID={id}&RequestingAgentID={}&METHOD=GETGROUP",
                Uuid::nil()
            ),
        )?;
    }
    expect_mapped(&rows[0].2, "RESULT", Some(&east.to_string()))?;
    expect_mapped(&rows[1].2, "RESULT", Some(&west.to_string()))?;
    expect_mapped(&rows[2].2, "RESULT", None)?;
    fs::write(run.join("group-east.xml"), &rows[0].2).map_err(|error| error.to_string())?;
    fs::write(run.join("group-west.xml"), &rows[1].2).map_err(|error| error.to_string())?;
    fs::write(run.join("group-missing.xml"), &rows[2].2).map_err(|error| error.to_string())?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn groups_remote(port: u16) -> Result<ferroan_region::groups::GroupsClient, String> {
    let config = ferroan_config::Config::parse(&format!(
        "[Groups]\nEnabled=true\nModule=Groups Module V2\n\
         ServicesConnectorModule=Groups Remote Service Connector\n\
         GroupsServerURI=http://127.0.0.1:{port}/\n"
    ))
    .map_err(|error| error.to_string())?;
    ferroan_region::groups::GroupsClient::from_config(&config).map_err(|error| error.to_string())
}

/// The local connector as the region's startup runs it since Q747: the
/// module and SQLite gates answer synchronously in `from_config`, and `open`
/// constructs the in-process Groups V2 service over the two pools. This phase
/// names no `[GridUserService]` connection, so the grid-user pool inherits the
/// groups one — the file the pinned Robust service already migrated
/// `GridUserStore` into, its own config inheriting `[DatabaseService]` for
/// both stores. Ferroan's `Pool::open` does not migrate (Q33a), so a file C#
/// never opened here would stop the open, as it stops a fresh region's start.
#[cfg(target_os = "linux")]
async fn groups_local(db: &str) -> Result<ferroan_region::groups::GroupsClient, String> {
    let mut config = ferroan_config::Config::parse(
        "[Groups]\nEnabled=true\nModule=Groups Module V2\n\
         ServicesConnectorModule=Groups Local Service Connector\nRealm=os_groups\n",
    )
    .map_err(|error| error.to_string())?;
    config.set(
        "DatabaseService",
        "StorageProvider",
        "OpenSim.Data.SQLite.dll",
    );
    config.set(
        "Groups",
        "ConnectionString",
        &format!("Data Source={db};Version=3"),
    );
    ferroan_region::groups::GroupsClient::open(&config)
        .await
        .map_err(|error| error.to_string())
}

/// One answer the two connectors must give alike, which is the row's claim.
/// The error strings are compared with the value, so a connector that refuses
/// where the other answers is a failure and not a pass.
#[cfg(target_os = "linux")]
fn alike<T: PartialEq + std::fmt::Debug>(
    name: &str,
    local: Result<T, ferroan_region::grid::GridError>,
    remote: Result<T, ferroan_region::grid::GridError>,
) -> Result<T, String> {
    let local = local.map_err(|error| error.to_string());
    let remote = remote.map_err(|error| error.to_string());
    if local != remote {
        return Err(format!(
            "{name}: the local connector answered {local:?} and the remote {remote:?}"
        ));
    }
    local
}

/// Two lists the pin's store answers with no `ORDER BY` — `RetrieveRoles` and
/// the role-member query beside it — compared after a sort, so a plan order
/// that differs between the two readers is not a failure. The fixture README
/// records the flip on the C# side alone, in about one run in ten.
#[cfg(target_os = "linux")]
fn alike_lists<K: Ord + std::fmt::Debug>(
    name: &str,
    local: Vec<K>,
    remote: Vec<K>,
) -> Result<(), String> {
    let (mut local, mut remote) = (local, remote);
    local.sort_unstable();
    remote.sort_unstable();
    if local != remote {
        return Err(format!(
            "{name}: the local connector answered {local:?} and the remote {remote:?}"
        ));
    }
    Ok(())
}

/// One group's roles as a comparable key, so a Local and a Remote answer can be
/// compared without the store's plan order mattering: the pin's role statements
/// carry no `ORDER BY`, and `fixtures/groups/README.md` records the order
/// flipping in about one run in ten on the C# side alone. Every field the two
/// connectors answer is in the key, so the comparison covers the settings the
/// create writes — the title and the description as much as the powers.
#[cfg(target_os = "linux")]
async fn role_keys(
    client: &ferroan_region::groups::GroupsClient,
    group: uuid::Uuid,
) -> Result<Vec<RoleKey>, String> {
    client
        .group_roles(uuid::Uuid::nil(), group)
        .await
        .map(|roles| roles.into_iter().map(RoleKey::of).collect())
        .map_err(|error| error.to_string())
}

/// One role of [`role_keys`]' comparison: the six fields
/// `GroupsService._GetGroupRoles` (1074-1097) fills and
/// `GroupsDataUtils.GroupRolesData` (357-369) renders, so the two connectors
/// are compared on all of them and not only on the ids.
#[cfg(target_os = "linux")]
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct RoleKey {
    role_id: u128,
    name: String,
    title: String,
    description: String,
    powers: u64,
    members: i32,
}

#[cfg(target_os = "linux")]
impl RoleKey {
    fn of(role: ferroan_services::groups::RoleRecord) -> Self {
        Self {
            role_id: role.role_id.as_u128(),
            name: role.name,
            title: role.title,
            description: role.description,
            powers: role.powers,
            members: role.members,
        }
    }
}

/// One agent's role-member pairs in one group, as a comparable key: the role id
/// and the member's principal text.
#[cfg(target_os = "linux")]
async fn member_keys(
    client: &ferroan_region::groups::GroupsClient,
    group: uuid::Uuid,
    agent: uuid::Uuid,
) -> Result<Vec<(u128, String)>, String> {
    client
        .group_role_members(agent, group)
        .await
        .map(|pairs| {
            pairs
                .into_iter()
                .map(|pair| (pair.role_id.as_u128(), pair.member_id))
                .collect()
        })
        .map_err(|error| error.to_string())
}

/// One ban as a comparable key — the principal's text and the second the ban
/// was stored, the two fields of `ExtendedGroupBanData`
/// (`GroupsExtendedData.cs` 33-38) — for the reason [`alike_lists`] gives for
/// the roles: `SQLiteGroupsData.RetrieveBans` (190) is `m_Bans.Get("GroupID",
/// …)` with no `ORDER BY`, so the two readers may answer the rows in a
/// different plan order.
#[cfg(target_os = "linux")]
async fn ban_keys(
    client: &ferroan_region::groups::GroupsClient,
    requesting: uuid::Uuid,
    group: uuid::Uuid,
) -> Result<Vec<(String, i32)>, String> {
    client
        .group_bans(requesting, group)
        .await
        .map(|bans| {
            bans.unwrap_or_default()
                .into_iter()
                .map(|ban| (ban.agent_id, ban.ban_time))
                .collect()
        })
        .map_err(|error| error.to_string())
}

/// One notice of a group's list as a comparable key: the nine fields
/// `ExtendedGroupNoticeData` carries (`GroupsExtendedData.cs` 75-99) and no
/// message, because the struct carries none and `_NoticeDataToData`
/// (1198-1216) does not read the column. Sorted by id for the reason
/// [`ban_keys`] gives.
#[cfg(target_os = "linux")]
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct NoticeKey {
    notice_id: u128,
    timestamp: u32,
    from_name: String,
    subject: String,
    has_attachment: bool,
    attachment_item_id: u128,
    attachment_name: String,
    attachment_type: u8,
    attachment_owner_id: String,
}

#[cfg(target_os = "linux")]
impl NoticeKey {
    fn of(record: ferroan_services::groups::NoticeRecord) -> Self {
        Self {
            notice_id: record.notice_id.as_u128(),
            timestamp: record.timestamp,
            from_name: record.from_name,
            subject: record.subject,
            has_attachment: record.has_attachment,
            attachment_item_id: record.attachment_item_id.as_u128(),
            attachment_name: record.attachment_name,
            attachment_type: record.attachment_type,
            attachment_owner_id: record.attachment_owner_id,
        }
    }
}

#[cfg(target_os = "linux")]
async fn notice_keys(
    client: &ferroan_region::groups::GroupsClient,
    requesting: uuid::Uuid,
    group: uuid::Uuid,
) -> Result<Vec<NoticeKey>, String> {
    client
        .group_notices(requesting, group)
        .await
        .map(|records| records.into_iter().map(NoticeKey::of).collect())
        .map_err(|error| error.to_string())
}

/// One row of a member list as a comparable key: the nine fields
/// `ExtendedGroupMembersData` carries (`GroupsExtendedData.cs` 53-65), which
/// `GetGroupMembers` (339-377) fills and `HandleGetGroupMembers` renders.
/// Sorted by the principal's text for the reason [`ban_keys`] gives —
/// `SQLiteGroupsData.RetrieveMembers` carries no `ORDER BY`, so the two readers
/// may answer the rows in a different plan order — and `online_status` is in the
/// key because the grid-user read behind it (359-371) answers `unknown` for a
/// principal the account store carries no row for.
#[cfg(target_os = "linux")]
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct MemberKey {
    agent_id: String,
    agent_powers: u64,
    contribution: i32,
    is_owner: bool,
    accept_notices: bool,
    list_in_profile: bool,
    access_token: String,
    online_status: String,
    title: String,
}

#[cfg(target_os = "linux")]
impl MemberKey {
    fn of(record: ferroan_services::groups::MemberRecord) -> Self {
        Self {
            agent_id: record.agent_id,
            agent_powers: record.agent_powers,
            contribution: record.contribution,
            is_owner: record.is_owner,
            accept_notices: record.accept_notices,
            list_in_profile: record.list_in_profile,
            access_token: record.access_token,
            online_status: record.online_status,
            title: record.title,
        }
    }
}

/// A group's member list as keys, for [`alike_lists`]. The requester is the one
/// the visibility rule at `GroupsService.cs` 326-330 reads, so the two calls
/// below compare the same list from an insider and from an outsider.
#[cfg(target_os = "linux")]
async fn member_list_keys(
    client: &ferroan_region::groups::GroupsClient,
    requesting: uuid::Uuid,
    group: uuid::Uuid,
) -> Result<Vec<MemberKey>, String> {
    client
        .group_members(requesting, group)
        .await
        .map(|records| records.into_iter().map(MemberKey::of).collect())
        .map_err(|error| error.to_string())
}

/// The roles one avatar holds in one group as [`RoleKey`]s, for [`alike_lists`].
/// `GetAgentGroupRoles` (699-724) fills four of the six fields and leaves the
/// description empty and the count zero, which is what the pin's own struct
/// defaults to and what `HandleGetAgentRoles` therefore renders (698); the
/// requester is not read on either arm, the pin carrying a `// TODO: check
/// permissions` at 702.
#[cfg(target_os = "linux")]
async fn held_role_keys(
    client: &ferroan_region::groups::GroupsClient,
    agent: uuid::Uuid,
    group: uuid::Uuid,
) -> Result<Vec<RoleKey>, String> {
    client
        .agent_group_roles(uuid::Uuid::nil(), &agent.to_string(), group)
        .await
        .map(|roles| roles.into_iter().map(RoleKey::of).collect())
        .map_err(|error| error.to_string())
}

/// `GroupsService.GetAgentGroupMemberships` (`Addons/OpenSim.Addons.Groups/Service/GroupsService.cs`
/// 817-843) fills and `GroupsModule.GetProfileListedGroupMemberships`
/// (`GroupsModule.cs` 1564-1605) answers — the row list one activate sends as
/// packet 389. Compared under [`alike_lists`] for the reason it gives: the
/// service's four statements carry no `ORDER BY`, so the two readers may answer
/// the rows in a different plan order. Every field the two connectors answer is
/// in the key, so the comparison covers the group's own fields and the
/// membership's as much as the powers.
#[cfg(target_os = "linux")]
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct GroupMembershipKey {
    group_id: uuid::Uuid,
    group_name: String,
    group_powers: u64,
    group_title: String,
    accept_notices: bool,
    access_token: String,
    active: bool,
    active_role: uuid::Uuid,
    allow_publish: bool,
    charter: String,
    contribution: i32,
    founder_id: uuid::Uuid,
    group_picture: uuid::Uuid,
    list_in_profile: bool,
    mature_publish: bool,
    membership_fee: i32,
    open_enrollment: bool,
    show_in_list: bool,
}

#[cfg(target_os = "linux")]
impl GroupMembershipKey {
    fn of(record: ferroan_services::groups::MembershipRecord) -> Self {
        Self {
            group_id: record.group_id,
            group_name: record.group_name,
            group_powers: record.group_powers,
            group_title: record.group_title,
            accept_notices: record.accept_notices,
            access_token: record.access_token,
            active: record.active,
            active_role: record.active_role,
            allow_publish: record.allow_publish,
            charter: record.charter,
            contribution: record.contribution,
            founder_id: record.founder_id,
            group_picture: record.group_picture,
            list_in_profile: record.list_in_profile,
            mature_publish: record.mature_publish,
            membership_fee: record.membership_fee,
            open_enrollment: record.open_enrollment,
            show_in_list: record.show_in_list,
        }
    }
}

/// The rows one activate answers with, from one connector. Both ids are the
/// agent's, which is what `group_activate` passes and what the pin's activate
/// path reaches through `SendAgentGroupDataUpdate(remoteClient, true)`'s
/// `GetProfileListedGroupMemberships(client, agent)` (1552), so the module's
/// `ListInProfile` filter (1580-1588) is not in the path and the two arms are
/// compared on the rows alone.
#[cfg(target_os = "linux")]
async fn group_membership_keys(
    client: &ferroan_region::groups::GroupsClient,
    agent: uuid::Uuid,
) -> Result<Vec<GroupMembershipKey>, String> {
    client
        .agent_group_memberships(agent, agent)
        .await
        .map(|records| records.into_iter().map(GroupMembershipKey::of).collect())
        .map_err(|error| error.to_string())
}

/// One scalar the run's groups store holds, read with the `sqlite3` the phase
/// seeds with. The pin's Robust and the in-process service share the one file,
/// so a row either wrote is a row both see, and the counts are what a ban's
/// two side effects rest on: the invitation withdrawn and the membership that
/// stays. The busy timeout is the pragma's because the read runs while Robust
/// holds the file open, and that pragma answers a row of its own — `sqlite3`
/// prints the value it set — so the count is the last line the command writes.
#[cfg(target_os = "linux")]
fn stored_count(db: &std::path::Path, sql: &str) -> Result<i64, String> {
    let output = std::process::Command::new("sqlite3")
        .arg("-bail")
        .arg(db)
        .arg(format!("PRAGMA busy_timeout=5000; {sql}"))
        .output()
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(format!(
            "could not read the groups store: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let count = text
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .ok_or_else(|| "the groups store answered nothing".to_owned())?;
    count
        .trim()
        .parse::<i64>()
        .map_err(|error| format!("the groups store answered {text:?}: {error}"))
}

/// The rows the search's rules turn on and the recorded seed does not carry.
/// The seed's two groups are unlisted, so `ShowInList = 1` is set on both, and
/// then come the four the rules are about: a proxy, which carries a
/// `Location`; a group with no member; an unlisted group with a member; and a
/// group whose name carries the two `LIKE` metacharacters the store escapes.
/// The rules are `SQLiteGroupsData.RetrieveGroups` (74-82) — `ShowInList = 1`
/// in every statement, and a `lower(Name) LIKE` match of the escaped pattern
/// wrapped in `%` on both sides with `ESCAPE '\'` — and
/// `GroupsService.FindGroups` (264-300), which drops the proxies and the
/// groups with no member. `fixtures/groups/README.md` describes the same six
/// groups the service fixture's own seed carries.
#[cfg(target_os = "linux")]
const SEARCH_SEED: &str = r#"
UPDATE os_groups_groups SET ShowInList=1 WHERE Name IN ('East','West');
INSERT INTO os_groups_groups(GroupID,Name,Location,ShowInList,FounderID,InsigniaID,OwnerRoleID) VALUES
 ('00000000-0000-0000-0000-00000000000c','Proxy Group','grid.example',1,'00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-000000000000'),
 ('00000000-0000-0000-0000-00000000000d','Bare Group','',1,'00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-000000000000'),
 ('00000000-0000-0000-0000-00000000000e','Hidden Group','',0,'00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-000000000000'),
 ('00000000-0000-0000-0000-00000000000f','Sale 100% _off','',1,'00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-000000000000');
INSERT INTO os_groups_membership(GroupID,PrincipalID,SelectedRoleID) VALUES
 ('00000000-0000-0000-0000-00000000000c','00000000-0000-0000-0000-000000000003','00000000-0000-0000-0000-000000000000'),
 ('00000000-0000-0000-0000-00000000000e','00000000-0000-0000-0000-000000000004','00000000-0000-0000-0000-000000000000'),
 ('00000000-0000-0000-0000-00000000000f','00000000-0000-0000-0000-000000000005','00000000-0000-0000-0000-000000000000');
"#;

/// The rows Q750's ban and notice calls turn on and neither seed above carries:
/// one pending invitation, for the avatar the ban is cast on, so the withdrawal
/// `GroupsService.BanAgents` makes at 1320-1322 has a row to withdraw and
/// the count below can see it gone. The invitation names East's Everyone role,
/// which the seed stores as the zero UUID, and its principal is the member the
/// seed puts in East.
#[cfg(target_os = "linux")]
const BAN_NOTICE_SEED: &str = r"
INSERT INTO os_groups_invites(InviteID,GroupID,RoleID,PrincipalID) VALUES
 ('00000000-0000-0000-0000-0000000000d1','00000000-0000-0000-0000-00000000000a','00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-000000000001');
";

/// The rows Q751's thirteen turn on, in a group of their own so that neither
/// seed above changes and Q748's and Q750's assertions still read the rows they
/// were written against. The group is unlisted (`ShowInList=0`) so the empty
/// search at 738-748 still names exactly East, `Sale 100% _off` and West, and
/// its name carries none of the nine queries the phase searches for.
///
/// It carries an owner who holds the role the group names and so every power
/// (`GroupRules.PowersOf` 161-175) while selecting Everyone, whose title is
/// `Member`: `MembershipOf` shows the title of the role the membership
/// selects, not of the role the group names (`GroupsService.cs` 789-790 and
/// 804-805), so the two readings differ here on purpose and the assertion
/// below asks for both. A member holds Everyone and nothing else, and a guest
/// is not a member and has one pending invitation naming Helpers.
/// Everyone carries 8, which is `ChangeOptions` and neither `INVITE` (1<<1),
/// `EJECT` (1<<2), `REMOVE_MEMBER` (1<<9) nor `ASSIGN_MEMBER` (1<<8), so the
/// member is the avatar every refusal by power is cast on. No principal row is
/// seeded, so the zero-group membership read has no active group to answer.
#[cfg(target_os = "linux")]
const Q751_SEED: &str = r"
INSERT INTO os_groups_groups(GroupID,Name,Location,ShowInList,FounderID,InsigniaID,OwnerRoleID) VALUES
 ('00000000-0000-0000-0000-000000000100','Q751 Band','',0,'00000000-0000-0000-0000-0000000000e1','00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-000000000101');
INSERT INTO os_groups_roles(GroupID,RoleID,Name,Title,Powers) VALUES
 ('00000000-0000-0000-0000-000000000100','00000000-0000-0000-0000-000000000000','Everyone','Member',8),
 ('00000000-0000-0000-0000-000000000100','00000000-0000-0000-0000-000000000101','Owners','Owner',0),
 ('00000000-0000-0000-0000-000000000100','00000000-0000-0000-0000-000000000102','Helpers','Helper',0);
INSERT INTO os_groups_membership(GroupID,PrincipalID,SelectedRoleID) VALUES
 ('00000000-0000-0000-0000-000000000100','00000000-0000-0000-0000-0000000000e1','00000000-0000-0000-0000-000000000000'),
 ('00000000-0000-0000-0000-000000000100','00000000-0000-0000-0000-0000000000e2','00000000-0000-0000-0000-000000000000');
INSERT INTO os_groups_rolemembership(GroupID,RoleID,PrincipalID) VALUES
 ('00000000-0000-0000-0000-000000000100','00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-0000000000e1'),
 ('00000000-0000-0000-0000-000000000100','00000000-0000-0000-0000-000000000101','00000000-0000-0000-0000-0000000000e1'),
 ('00000000-0000-0000-0000-000000000100','00000000-0000-0000-0000-000000000000','00000000-0000-0000-0000-0000000000e2');
INSERT INTO os_groups_invites(InviteID,GroupID,RoleID,PrincipalID) VALUES
 ('00000000-0000-0000-0000-0000000000d3','00000000-0000-0000-0000-000000000100','00000000-0000-0000-0000-000000000102','00000000-0000-0000-0000-0000000000e6');
";

/// Q748's evidence: the nine region-side calls over one SQLite file, with the
/// pinned C# Robust answering the Remote connector and the in-process service
/// answering the Local one, so that "Local and remote connector give the same
/// answers" is measured and not asserted. Where the pin's own two connectors
/// disagree — an empty search, and an update of a group with no row — the
/// disagreement is measured on both sides and expected, because reproducing it
/// is what the row asks for (`docs/found/Q748.md` records the run). Q750 adds
/// the five ban and notice calls to the same file and the same comparison, and
/// reads the ban's two side effects off the file itself, because no connector
/// member lists an invitation. Q751 adds the thirteen member, invite, role and
/// membership calls to a group of their own, which keeps the rows Q748's and
/// Q750's assertions were written against unchanged, and reads the six writes
/// the interface declares `void` back off the file the same way.
///
/// The writes are sequenced so that one side writes at a time: the create goes
/// through the Local connector and both read it, the update and the three role
/// calls go through the Remote connector and both read them. A write through
/// one process is visible to the other because both open the same file.
#[cfg(target_os = "linux")]
fn groups_connector(run: &std::path::Path) -> Result<(), String> {
    use std::fs;
    use std::io::Write;
    use std::process::Command;
    use uuid::Uuid;

    let fixture = crate::repo_root().join("fixtures");
    let db = run.join("groups-connector.db");
    fs::copy(fixture.join("db/sqlite/os_groups_Store.db"), &db)
        .map_err(|error| error.to_string())?;
    let seed = fs::read_to_string(fixture.join("group-memberships/seed.sql"))
        .map_err(|error| error.to_string())?;
    for sql in [
        seed,
        SEARCH_SEED.to_string(),
        BAN_NOTICE_SEED.to_string(),
        Q751_SEED.to_string(),
    ] {
        let mut child = Command::new("sqlite3")
            .arg("-bail")
            .arg(&db)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .map_err(|error| error.to_string())?;
        child
            .stdin
            .as_mut()
            .ok_or("sqlite3 has no stdin")?
            .write_all(sql.as_bytes())
            .map_err(|error| error.to_string())?;
        let output = child
            .wait_with_output()
            .map_err(|error| error.to_string())?;
        if !output.status.success() {
            return Err(format!(
                "could not seed the groups store: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
    }
    let port = crate::ports::alloc_dynamic()?;
    let db_text = db.to_str().ok_or("groups database path is not utf-8")?;
    let ini = format!(
        "[Const]\nBaseHostname=127.0.0.1\nPrivatePort={port}\nPublicPort={port}\n\
         [Startup]\nRegistryLocation=.\nConsoleHistoryFileEnabled=false\n\
         EnableRobustSelfsignedCertSupport=false\n\
         [Network]\nport={port}\nbind_ip_address=127.0.0.1\n\
         [ServiceList]\nGroupsServiceConnector={port}/OpenSim.Addons.Groups.dll:GroupsServiceRobustConnector\n\
         [DatabaseService]\nStorageProvider=OpenSim.Data.SQLite.dll\n\
         ConnectionString=\"URI=file:{db_text}\"\n"
    );
    let mut server = start_robust(run, "groups-connector", &ini)?;
    crate::assets::wait_service(
        &mut server,
        "groups",
        port,
        &run.join("groups-connector-robust.log"),
    )?;
    let east = Uuid::from_u128(10);
    let founder = Uuid::from_u128(2);
    let member = Uuid::from_u128(1);
    let outsider = Uuid::from_u128(7);
    let new_role = Uuid::from_u128(0x50);
    let refused_role = Uuid::from_u128(0x51);
    let missing = Uuid::from_u128(99);
    let created_name = "Q748 test group";
    // Q750's second banned avatar and the four notice ids. The two writes' ids
    // are the ones the bodies below name, so they live here and not inside the
    // block that makes the calls.
    let third = Uuid::from_u128(3);
    let plain_notice = Uuid::from_u128(0xf1);
    let attached_notice = Uuid::from_u128(0xf2);
    let refused_notice = Uuid::from_u128(0xf3);
    let absent_notice = Uuid::from_u128(0xf4);
    let item = Uuid::from_u128(0xb2);
    let holder = Uuid::from_u128(0xc1);
    // Q751's group and the four avatars in it: the owner who holds the role the
    // group names and so every power, the member who holds Everyone and nothing
    // else, the guest who is not a member and has the pending invitation, and
    // the newcomer every add and every role write acts on.
    let band = Uuid::from_u128(0x100);
    let band_owner = Uuid::from_u128(0xe1);
    let band_member = Uuid::from_u128(0xe2);
    let guest = Uuid::from_u128(0xe6);
    let newcomer = Uuid::from_u128(0xe4);
    let band_invite = Uuid::from_u128(0xd3);
    let band_helpers = Uuid::from_u128(0x102);
    let band_owners = Uuid::from_u128(0x101);
    let band_no_such_role = Uuid::from_u128(0xd9);
    let band_token = Uuid::from_u128(0xe5).to_string();
    let band_owner_text = band_owner.to_string();
    let band_member_text = band_member.to_string();
    let guest_text = guest.to_string();
    let newcomer_text = newcomer.to_string();
    // The same readiness the `groups` phase takes: the service answers a record
    // before the phase's own calls start, and this one request goes direct to
    // Robust, so the capture below holds only the phase's calls.
    wait_direct(
        port,
        "/groups",
        &format!(
            "GroupID={east}&RequestingAgentID={}&METHOD=GETGROUP",
            Uuid::nil()
        ),
        &east.to_string(),
    )?;
    let capture = run.join("groups-connector.cap");
    let (front, proxies) = proxy(port, &capture)?;
    let remote = groups_remote(front.port())?;

    let created = proxies.block_on(async {
        let local = groups_local(db_text).await?;
        let fail = |why: String| -> Result<Uuid, String> { Err(why) };

        // The reads both connectors answer from the same rows.
        alike(
            "the record by id",
            local.group_record(Uuid::nil(), east, None).await,
            remote.group_record(Uuid::nil(), east, None).await,
        )?
        .ok_or_else(|| "East has no record".to_string())?;
        alike(
            "the record by name",
            local
                .group_record(Uuid::nil(), Uuid::nil(), Some("East"))
                .await,
            remote
                .group_record(Uuid::nil(), Uuid::nil(), Some("East"))
                .await,
        )?;
        // A zero id with no name answers none on both sides, and the remote one
        // sends nothing (`GroupsServiceRemoteConnector.cs` 138-139).
        alike(
            "no id and no name",
            local.group_record(Uuid::nil(), Uuid::nil(), None).await,
            remote.group_record(Uuid::nil(), Uuid::nil(), None).await,
        )?;
        // An empty name is not a name on the remote side and is a lookup on the
        // local one; neither finds a row, so both answer none.
        alike(
            "an empty name",
            local.group_record(Uuid::nil(), Uuid::nil(), Some("")).await,
            remote
                .group_record(Uuid::nil(), Uuid::nil(), Some(""))
                .await,
        )?;

        // The search, with its visibility and location rules.
        for query in [
            "East",
            "east",
            "100%",
            "_off",
            "Sale",
            "Proxy",
            "Bare",
            "Hidden",
            "NoSuchGroup",
        ] {
            alike(
                &format!("the search for {query:?}"),
                local.find_groups(Uuid::nil(), query).await,
                remote.find_groups(Uuid::nil(), query).await,
            )?;
        }
        let hits = local
            .find_groups(Uuid::nil(), "")
            .await
            .map_err(|e| e.to_string())?;
        let mut names: Vec<String> = hits.iter().map(|hit| hit.group_name.clone()).collect();
        // Sorted, because `RetrieveGroups` carries no `ORDER BY` on either side.
        names.sort_unstable();
        if names
            != [
                "East".to_owned(),
                "Sale 100% _off".to_owned(),
                "West".to_owned(),
            ]
        {
            return fail(format!(
                "the empty search listed {names:?}; the proxy, the memberless group \
                 and the unlisted one are dropped and the shown ones are listed"
            ));
        }
        if local
            .find_groups(Uuid::nil(), "100%")
            .await
            .map_err(|e| e.to_string())?
            .len()
            != 1
            || local
                .find_groups(Uuid::nil(), "_off")
                .await
                .map_err(|e| e.to_string())?
                .len()
                != 1
        {
            return fail("the two LIKE metacharacters were not escaped".to_string());
        }

        alike_lists(
            "the seeded roles",
            role_keys(&local, east).await?,
            role_keys(&remote, east).await?,
        )?;
        alike_lists(
            "the seeded role members",
            member_keys(&local, east, member).await?,
            member_keys(&remote, east, member).await?,
        )?;
        // An outsider reads only the members of a visible role, and none of the
        // seeded roles carries `MemberVisible`.
        alike_lists(
            "an outsider's role members",
            member_keys(&local, east, outsider).await?,
            member_keys(&remote, east, outsider).await?,
        )?;

        // The create, through the Local connector, read back by both.
        let (created, reason) = local
            .create_group(
                founder,
                created_name,
                "The Q748 charter",
                true,
                Uuid::nil(),
                250,
                true,
                false,
                false,
                founder,
            )
            .await
            .map_err(|error| error.to_string())?;
        if !reason.is_empty() || created.is_nil() {
            return fail(format!("the create answered {reason:?} and {created}"));
        }
        let local_three = role_keys(&local, created).await?;
        alike_lists(
            "the three roles after a create",
            local_three.clone(),
            role_keys(&remote, created).await?,
        )?;
        let mut names: Vec<&str> = local_three.iter().map(|key| key.name.as_str()).collect();
        names.sort_unstable();
        if names != ["Everyone", "Officers", "Owners"] {
            return fail(format!("the create left {names:?}"));
        }
        for key in &local_three {
            // `add_agent_to_group_row` (1793-1801) adds the founder to Everyone
            // and to the role it is given, so the create leaves it holding
            // Everyone and Owners; TB331 is the Officers row, which the pin's
            // dead second membership call never stores. The title and the
            // description of each are the ones `CreateGroup` builds (866-867,
            // 878-880 and 891-893), and the `alike_lists` above compared them
            // on both connectors, which is what the README's claim rests on.
            let expected = match key.name.as_str() {
                "Everyone" => (ferroan_services::groups::DEFAULT_EVERYONE_POWERS, 1),
                "Officers" => (ferroan_services::groups::OFFICERS_POWERS, 0),
                "Owners" => (ferroan_services::groups::OWNER_POWERS, 1),
                other => return fail(format!("the create left a {other} role")),
            };
            if (key.powers, key.members) != expected {
                return fail(format!(
                    "the {} role carries {} powers and {} members, \
                     expected {expected:?} (TB331: the dead second membership call \
                     leaves the founder out of Officers)",
                    key.name, key.powers, key.members
                ));
            }
        }
        alike(
            "the created record",
            local.group_record(Uuid::nil(), created, None).await,
            remote.group_record(Uuid::nil(), created, None).await,
        )?
        .ok_or_else(|| "the created group has no record".to_string())?;
        alike(
            "the search for the created group",
            local.find_groups(Uuid::nil(), created_name).await,
            remote.find_groups(Uuid::nil(), created_name).await,
        )?;

        // The update and the three role calls, through the Remote connector,
        // read back by both.
        if !remote
            .update_group(
                founder,
                created,
                "The Q748 charter v2",
                false,
                Uuid::from_u128(0xb3),
                750,
                false,
                true,
                true,
            )
            .await
            .map_err(|error| error.to_string())?
        {
            return fail("the update of the created group was refused".to_string());
        }
        let after = alike(
            "the updated record",
            local.group_record(Uuid::nil(), created, None).await,
            remote.group_record(Uuid::nil(), created, None).await,
        )?
        .ok_or_else(|| "the updated group has no record".to_string())?;
        if after.charter != "The Q748 charter v2"
            || after.membership_fee != 750
            || after.show_in_list
            || after.open_enrollment
            || after.group_picture != Uuid::from_u128(0xb3)
        {
            return fail(format!("the update left {after:?}"));
        }
        if !remote
            .add_group_role(
                founder,
                created,
                new_role,
                "Helpers",
                "The Q748 role",
                "Helper",
                8,
            )
            .await
            .map_err(|error| error.to_string())?
        {
            return fail("the owner's role create was refused".to_string());
        }
        alike_lists(
            "the roles after the create",
            role_keys(&local, created).await?,
            role_keys(&remote, created).await?,
        )?;
        if !remote
            .update_group_role(
                founder,
                created,
                new_role,
                "Helpers renamed",
                "The Q748 role",
                "Helper",
                16,
            )
            .await
            .map_err(|error| error.to_string())?
        {
            return fail("the owner's role update was refused".to_string());
        }
        let helpers = local
            .group_roles(Uuid::nil(), created)
            .await
            .map_err(|error| error.to_string())?
            .into_iter()
            .find(|role| role.role_id == new_role)
            .ok_or("the new role is gone")?;
        if helpers.name != "Helpers renamed" || helpers.powers != 16 {
            return fail(format!("the role update left {helpers:?}"));
        }
        remote
            .remove_group_role(founder, created, new_role)
            .await
            .map_err(|error| error.to_string())?;
        alike_lists(
            "the roles after the delete",
            role_keys(&local, created).await?,
            role_keys(&remote, created).await?,
        )?;
        if local
            .group_roles(Uuid::nil(), created)
            .await
            .map_err(|error| error.to_string())?
            .iter()
            .any(|role| role.role_id == new_role)
        {
            return fail("the deleted role is still there".to_string());
        }

        // Every refusal by power, on both connectors: agent seven holds no role
        // in the created group, so `CreateRole` and `DeleteRole` are both out
        // of reach (`GroupsService.cs` 385-398 and 434-464).
        if remote
            .add_group_role(outsider, created, refused_role, "Sneaky", "d", "t", 8)
            .await
            .map_err(|error| error.to_string())?
            || local
                .add_group_role(outsider, created, refused_role, "Sneaky", "d", "t", 8)
                .await
                .map_err(|error| error.to_string())?
        {
            return fail("an outsider created a role".to_string());
        }
        if remote
            .update_group_role(outsider, created, new_role, "Sneaky", "d", "t", 8)
            .await
            .map_err(|error| error.to_string())?
            || local
                .update_group_role(outsider, created, new_role, "Sneaky", "d", "t", 8)
                .await
                .map_err(|error| error.to_string())?
        {
            return fail("an outsider changed a role".to_string());
        }
        // The delete answers nothing whatever happened, and `HandleRemoveRole`
        // writes `"true"` even for a refused one (515-531), so the refusal is
        // read off the rows and not off the reply: agent seven holds no role in
        // the created group, so `DeleteRole` is out of reach and the Officers
        // role survives both connectors' attempt at it.
        let officers = local
            .group_roles(Uuid::nil(), created)
            .await
            .map_err(|error| error.to_string())?
            .into_iter()
            .find(|role| role.name == "Officers")
            .ok_or_else(|| "the created group has no Officers role".to_string())?
            .role_id;
        remote
            .remove_group_role(outsider, created, officers)
            .await
            .map_err(|error| error.to_string())?;
        local
            .remove_group_role(outsider, created, officers)
            .await
            .map_err(|error| error.to_string())?;
        alike_lists(
            "the roles after a refused delete",
            role_keys(&local, created).await?,
            role_keys(&remote, created).await?,
        )?;
        let left = local
            .group_roles(Uuid::nil(), created)
            .await
            .map_err(|error| error.to_string())?;
        if left.len() != 3 || !left.iter().any(|role| role.role_id == officers) {
            return fail("the refused delete deleted a role".to_string());
        }

        // The two places the pin's own connectors disagree, measured on both.
        // An empty search: the remote connector answers no hits without sending
        // a request (160-161), and the local one lists every shown group with a
        // member, because the store's empty pattern is `ShowInList = 1` alone.
        if !remote
            .find_groups(Uuid::nil(), "")
            .await
            .map_err(|e| e.to_string())?
            .is_empty()
        {
            return fail("the remote connector answered hits for an empty search".to_string());
        }
        if local
            .find_groups(Uuid::nil(), "")
            .await
            .map_err(|e| e.to_string())?
            .is_empty()
        {
            return fail("the local connector answered no hits for an empty search".to_string());
        }
        // An update of a group with no row: the local module answers true
        // whatever the service did (152-158), and the remote one answers false
        // because `HandleAddOrUpdateGroup` re-reads the record and writes
        // `NullResult("Internal Error")` (279-288).
        if local
            .update_group(
                founder,
                missing,
                "x",
                false,
                Uuid::nil(),
                0,
                true,
                true,
                true,
            )
            .await
            .map_err(|error| error.to_string())?
        {
        } else {
            return fail("the local connector refused an update of a missing group".to_string());
        }
        if remote
            .update_group(
                founder,
                missing,
                "x",
                false,
                Uuid::nil(),
                0,
                true,
                true,
                true,
            )
            .await
            .map_err(|error| error.to_string())?
        {
            return fail("the remote connector answered an update of a missing group".to_string());
        }
        // The evidence file, so a reader can see the reply the assertions above
        // read: the created group's record in the pin's own fifteen-key form.
        let record = alike(
            "the created record for the file",
            local.group_record(Uuid::nil(), created, None).await,
            remote.group_record(Uuid::nil(), created, None).await,
        )?
        .ok_or_else(|| "the created group has no record".to_string())?;
        std::fs::write(
            run.join("group-connector-created.xml"),
            ferroan_http::build_xml_response(&ferroan_services::groups::group_record(&record))
                .map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())?;
        // ---- Q750: the bans and the notices, over the same file ----
        //
        // The founder holds East's Owners role, whose stored powers are `0` and
        // whose holder `GroupRules.PowersOf` answers with all of them, so it may
        // ban and send notices. `member` holds East's Everyone role and its Land
        // role, whose eight and 33554432 carry neither `GroupBanAccess` (bit 51)
        // nor `SendNotices` (bit 42), and is the refused side of both pairs.
        // Each write goes through one connector and is read back by the other,
        // which is what "through the one set of rules, local and remote" rests
        // on: the Remote arm's answers come from the pin's own `GroupsService`
        // over the pin's own SQLite plugin.
        let east_text = east.to_string();
        let member_text = member.to_string();

        // The list before any write is empty on both, and a member's read of it
        // is no answer on both: `GetGroupBans` answers null for a requester it
        // may not read (1271-1275) and the remote connector reads a null
        // `RESULT` as none (373-374).
        let before = alike(
            "the ban list before a write",
            local.group_bans(founder, east).await,
            remote.group_bans(founder, east).await,
        )?
        .ok_or_else(|| "East has no ban list to read".to_string())?;
        if !before.is_empty() {
            return fail(format!(
                "East holds {before:?} bans before the run cast one"
            ));
        }
        if alike(
            "a member's ban list",
            local.group_bans(member, east).await,
            remote.group_bans(member, east).await,
        )?
        .is_some()
        {
            return fail("a member holding eight powers read East's ban list".to_string());
        }

        // What the ban must not touch: `member`'s membership in East and the two
        // role memberships the seed leaves it. The viewer ejects a banned member
        // itself (`GroupsService.cs` 1281-1282), so both stay until it does, and
        // the invitation the seed added for it is the one row the ban takes.
        let kept = |table: &str| -> Result<i64, String> {
            stored_count(
                &db,
                &format!(
                    "SELECT COUNT(*) FROM {table} WHERE GroupID='{east_text}' AND PrincipalID='{member_text}'"
                ),
            )
        };
        let membership = kept("os_groups_membership")?;
        let roles = kept("os_groups_rolemembership")?;
        let invites = stored_count(
            &db,
            &format!(
                "SELECT COUNT(*) FROM os_groups_invites WHERE GroupID='{east_text}'"
            ),
        )?;
        if (membership, roles, invites) != (1, 2, 1) {
            return fail(format!(
                "the seed left {membership} membership, {roles} role membership and \
                 {invites} invitation rows in East; expected 1, 2 and 1"
            ));
        }

        // The ban, cast by the pin's own service. `BanAgents` skips the
        // requester and an owner (1299-1300) and one already banned
        // (1301-1302), stores the second `Util.UnixTimeSinceEpoch` answered
        // (1313) and withdraws the banned avatar's pending invitation
        // (1320-1322), so the answer is a true and the two side effects are
        // rows of the file both connectors read.
        if !remote
            .change_group_bans(founder, east, true, &[member.to_string()])
            .await
            .map_err(|error| error.to_string())?
        {
            return fail("the remote connector refused a ban the founder may cast".to_string());
        }
        if stored_count(
            &db,
            &format!(
                "SELECT COUNT(*) FROM os_groups_invites WHERE GroupID='{east_text}'"
            ),
        )? != 0
        {
            return fail("the pin's ban left the member's pending invitation".to_string());
        }
        if (kept("os_groups_membership")?, kept("os_groups_rolemembership")?) != (membership, roles)
        {
            return fail("the pin's ban ejected the member".to_string());
        }
        let after_pin = ban_keys(&local, founder, east).await?;
        alike_lists(
            "the ban list after the pin's ban",
            after_pin.clone(),
            ban_keys(&remote, founder, east).await?,
        )?;
        if after_pin.len() != 1 || after_pin[0].0 != member_text || after_pin[0].1 <= 0 {
            return fail(format!(
                "the ban list reads {after_pin:?}; expected one ban on {member_text} \
                 with the second the pin stored"
            ));
        }

        // The same call through the in-process service, on a second avatar, so
        // the list holds two and both connectors read both.
        if !local
            .change_group_bans(founder, east, true, &[third.to_string()])
            .await
            .map_err(|error| error.to_string())?
        {
            return fail("the local connector refused a ban the founder may cast".to_string());
        }
        let both = ban_keys(&local, founder, east).await?;
        alike_lists(
            "the ban list after both bans",
            both.clone(),
            ban_keys(&remote, founder, east).await?,
        )?;
        if both.len() != 2 {
            return fail(format!("the two bans left {both:?}"));
        }

        // The two refusals, and the lift. A member without the bit is refused by
        // both (1288-1293), a ban of the requester changes nothing on both
        // (1299-1300), `UnbanAgents` has neither test and answers the OR of the
        // deletes (1328-1339), so a second lift of one avatar is false.
        let refused_by_power = alike(
            "a member's ban",
            local
                .change_group_bans(member, east, true, &[third.to_string()])
                .await,
            remote
                .change_group_bans(member, east, true, &[third.to_string()])
                .await,
        )?;
        let self_ban = alike(
            "a ban of the requester",
            local
                .change_group_bans(founder, east, true, &[founder.to_string()])
                .await,
            remote
                .change_group_bans(founder, east, true, &[founder.to_string()])
                .await,
        )?;
        if refused_by_power || self_ban {
            return fail(format!(
                "a member's ban answered {refused_by_power} and a ban of the requester \
                 {self_ban}; both are false"
            ));
        }
        if !remote
            .change_group_bans(founder, east, false, &[member.to_string(), third.to_string()])
            .await
            .map_err(|error| error.to_string())?
        {
            return fail("the remote connector refused a lift of two bans".to_string());
        }
        let lifted = ban_keys(&local, founder, east).await?;
        alike_lists(
            "the ban list after the lift",
            lifted.clone(),
            ban_keys(&remote, founder, east).await?,
        )?;
        if !lifted.is_empty() {
            return fail(format!("the lift left {lifted:?}"));
        }
        if alike(
            "a second lift",
            local
                .change_group_bans(founder, east, false, &[member.to_string()])
                .await,
            remote
                .change_group_bans(founder, east, false, &[member.to_string()])
                .await,
        )? {
            return fail("a second lift of one avatar answered true".to_string());
        }

        // The two notices: one the in-process service stores and one the pin's
        // service stores with its four attachment fields. `AddGroupNotice` needs
        // `SendNotices`, which neither of East's two seeded roles for `member`
        // carries, so the member's notice is refused by both and the list below
        // holds two and not three.
        if !local
            .add_group_notice(
                founder,
                east,
                plain_notice,
                "Ann",
                "Plain",
                "first line\nsecond",
                false,
                0,
                "",
                Uuid::nil(),
                "",
            )
            .await
            .map_err(|error| error.to_string())?
        {
            return fail("the local connector refused a notice the founder may send".to_string());
        }
        if !remote
            .add_group_notice(
                founder,
                east,
                attached_notice,
                "Bob",
                "With a file",
                "see attached",
                true,
                3,
                "notes.txt",
                item,
                &holder.to_string(),
            )
            .await
            .map_err(|error| error.to_string())?
        {
            return fail("the remote connector refused a notice the founder may send".to_string());
        }
        if alike(
            "a member's notice",
            local
                .add_group_notice(
                    member,
                    east,
                    refused_notice,
                    "Ann",
                    "Refused",
                    "text",
                    false,
                    0,
                    "",
                    Uuid::nil(),
                    "",
                )
                .await,
            remote
                .add_group_notice(
                    member,
                    east,
                    refused_notice,
                    "Ann",
                    "Refused",
                    "text",
                    false,
                    0,
                    "",
                    Uuid::nil(),
                    "",
                )
                .await,
        )? {
            return fail("a member without SendNotices stored a notice".to_string());
        }
        let listed = notice_keys(&local, founder, east).await?;
        alike_lists(
            "the notice list",
            listed.clone(),
            notice_keys(&remote, founder, east).await?,
        )?;
        if listed.len() != 2 {
            return fail(format!("the two notices left {listed:?}"));
        }
        let plain = alike(
            "the plain notice",
            local.group_notice(founder, plain_notice).await,
            remote.group_notice(founder, plain_notice).await,
        )?
        .ok_or_else(|| "the plain notice did not read back".to_string())?;
        if plain.record.subject != "Plain"
            || plain.message != "first line\nsecond"
            || plain.record.has_attachment
            || plain.record.timestamp == 0
            || plain.record.from_name != "Ann"
            || plain.group_id != east
        {
            return fail(format!("the plain notice read back as {plain:?}"));
        }
        let attached = alike(
            "the attached notice",
            local.group_notice(founder, attached_notice).await,
            remote.group_notice(founder, attached_notice).await,
        )?
        .ok_or_else(|| "the attached notice did not read back".to_string())?;
        if (
            attached.record.attachment_name.as_str(),
            attached.record.attachment_type,
            attached.record.attachment_item_id,
            attached.record.attachment_owner_id.as_str(),
        ) != (
            "notes.txt",
            3,
            item,
            holder.to_string().as_str(),
        ) {
            return fail(format!(
                "the attached notice's four fields read back as {attached:?}"
            ));
        }
        if alike(
            "an absent notice",
            local.group_notice(founder, absent_notice).await,
            remote.group_notice(founder, absent_notice).await,
        )?
        .is_some()
        {
            return fail("an absent notice read back".to_string());
        }

        // Q751's thirteen, over the band the seed added. The reads come first
        // and change nothing, then the refusals, every one of them a power the
        // band's member does not hold, then the writes — each through one
        // connector and each read back through both, because seven of the
        // thirteen answer nothing and the file is the only witness of what they
        // did. The zero-group membership read is here and not later: no principal
        // row is seeded, so it answers none, and W-f below gives the newcomer one.
        alike_lists(
            "the band's member list",
            member_list_keys(&local, band_owner, band).await?,
            member_list_keys(&remote, band_owner, band).await?,
        )?;
        // An outsider's list carries no title: `GetGroupMembers` filters the
        // visible roles (326-330) and no role of the band carries `MemberVisible`.
        alike_lists(
            "an outsider's member list",
            member_list_keys(&local, outsider, band).await?,
            member_list_keys(&remote, outsider, band).await?,
        )?;
        alike_lists(
            "the roles the band's owner holds",
            held_role_keys(&local, band_owner, band).await?,
            held_role_keys(&remote, band_owner, band).await?,
        )?;
        alike_lists(
            "the roles the band's member holds",
            held_role_keys(&local, band_member, band).await?,
            held_role_keys(&remote, band_member, band).await?,
        )?;
        let owner_membership = alike(
            "the owner's membership",
            local
                .group_membership(band_owner, &band_owner_text, band)
                .await,
            remote
                .group_membership(band_owner, &band_owner_text, band)
                .await,
        )?
        .ok_or_else(|| "the band's owner has no membership".to_string())?;
        if owner_membership.group_name != "Q751 Band"
            || owner_membership.group_title != "Member"
            || owner_membership.group_powers != u64::MAX
            || owner_membership.active_role != Uuid::nil()
        {
            return fail(format!(
                "the band's owner read back as {owner_membership:?}; the title is the selected \
                 role's and the seed selects Everyone for the owner, so it names a Member \
                 whatever else the owner holds, while the powers are every bit because the \
                 owner holds the role the group names, whose own stored mask is 0"
            ));
        }
        if alike(
            "a membership with no group",
            local
                .group_membership(band_owner, &band_owner_text, Uuid::nil())
                .await,
            remote
                .group_membership(band_owner, &band_owner_text, Uuid::nil())
                .await,
        )?
        .is_some()
        {
            return fail("the zero group answered an active membership".to_string());
        }
        let invitation = alike(
            "the pending invitation",
            local
                .agent_to_group_invite(band_owner, band_invite)
                .await,
            remote
                .agent_to_group_invite(band_owner, band_invite)
                .await,
        )?
        .ok_or_else(|| "the seeded invitation did not read back".to_string())?;
        if invitation.group_id != band
            || invitation.role_id != band_helpers
            || invitation.agent_id != guest_text
        {
            return fail(format!("the seeded invitation read back as {invitation:?}"));
        }
        if alike(
            "an absent invitation",
            local
                .agent_to_group_invite(band_owner, absent_notice)
                .await,
            remote
                .agent_to_group_invite(band_owner, absent_notice)
                .await,
        )?
        .is_some()
        {
            return fail("an absent invitation read back".to_string());
        }

        // The refusals. Each is a call both arms answer alike, and the four that
        // answer a value carry the service's own reason (488-493, 515-522,
        // 523-529); the four void ones answer nothing, so the file is the witness
        // that neither stored a row. The band's member holds Everyone and whose
        // powers are 8, which is `ChangeOptions` and none of `INVITE` (1<<1),
        // `EJECT` (1<<2), `REMOVE_MEMBER` (1<<9) or `ASSIGN_MEMBER` (1<<8).
        if alike(
            "an add by a member with no power",
            local
                .add_agent_to_group(band_member, &newcomer_text, band, band_helpers, "")
                .await,
            remote
                .add_agent_to_group(band_member, &newcomer_text, band, band_helpers, "")
                .await,
        )?
        .0
        {
            return fail("a member with no INVITE added an avatar".to_string());
        }
        if alike(
            "an add to a group with no row",
            local
                .add_agent_to_group(band_owner, &newcomer_text, missing, band_helpers, "")
                .await,
            remote
                .add_agent_to_group(band_owner, &newcomer_text, missing, band_helpers, "")
                .await,
        )?
        .1
            != "No such group"
        {
            return fail("an add to a group with no row answered no reason".to_string());
        }
        if alike(
            "an add to a role with no row",
            local
                .add_agent_to_group(band_owner, &newcomer_text, band, band_no_such_role, "")
                .await,
            remote
                .add_agent_to_group(band_owner, &newcomer_text, band, band_no_such_role, "")
                .await,
        )?
        .1
            != "No such role"
        {
            return fail("an add to a role with no row answered no reason".to_string());
        }
        if alike(
            "a join to a group closed to enrollment",
            local
                .add_agent_to_group(newcomer, &newcomer_text, band, Uuid::nil(), "")
                .await,
            remote
                .add_agent_to_group(newcomer, &newcomer_text, band, Uuid::nil(), "")
                .await,
        )?
        .1
            != "This group is not open to enrollment"
        {
            return fail("a closed group answered no reason".to_string());
        }
        if alike(
            "an invite by a member with no power",
            local
                .add_agent_to_group_invite(band_member, band_invite, band, band_helpers, &newcomer_text)
                .await,
            remote
                .add_agent_to_group_invite(band_member, band_invite, band, band_helpers, &newcomer_text)
                .await,
        )? {
            return fail("a member with no INVITE sent an invitation".to_string());
        }
        if alike(
            "an invite to one already a member",
            local
                .add_agent_to_group_invite(band_owner, band_invite, band, band_helpers, &band_member_text)
                .await,
            remote
                .add_agent_to_group_invite(band_owner, band_invite, band, band_helpers, &band_member_text)
                .await,
        )? {
            return fail("an invitation was sent to one already a member".to_string());
        }
        alike(
            "a role assignment by a member with no power",
            local
                .add_agent_to_group_role(band_member, &newcomer_text, band, band_helpers)
                .await,
            remote
                .add_agent_to_group_role(band_member, &newcomer_text, band, band_helpers)
                .await,
        )?;
        alike(
            "a role removal by a member with no power",
            local
                .remove_agent_from_group_role(band_member, &newcomer_text, band, band_helpers)
                .await,
            remote
                .remove_agent_from_group_role(band_member, &newcomer_text, band, band_helpers)
                .await,
        )?;
        alike(
            "an eject by a member with no power",
            local
                .remove_agent_from_group(band_member, &band_owner_text, band)
                .await,
            remote
                .remove_agent_from_group(band_member, &band_owner_text, band)
                .await,
        )?;
        alike(
            "an invitation withdrawal by a stranger",
            local
                .remove_agent_to_group_invite(outsider, band_invite)
                .await,
            remote
                .remove_agent_to_group_invite(outsider, band_invite)
                .await,
        )?;
        let band_roles = |principal: Uuid| {
            format!(
                "SELECT COUNT(*) FROM os_groups_rolemembership
                 WHERE GroupID='{band}' AND RoleID='{band_helpers}' AND PrincipalID='{principal}'"
            )
        };
        if (
            stored_count(&db, &band_roles(newcomer))?,
            stored_count(
                &db,
                &format!(
                    "SELECT COUNT(*) FROM os_groups_membership WHERE GroupID='{band}' AND PrincipalID='{newcomer}'"
                ),
            )?,
            stored_count(
                &db,
                &format!(
                    "SELECT COUNT(*) FROM os_groups_invites WHERE InviteID='{band_invite}'"
                ),
            )?,
        ) != (0, 0, 1)
        {
            return fail("a refusal stored a row".to_string());
        }

        // The two adds, one through each connector: the newcomer through the
        // local one and the guest — who holds the pending invitation naming
        // Helpers, so the invited branch at 510-512 admits them without a power —
        // through the pin's. Both answer true and both store the same row, and
        // both read back alike.
        if !local
            .add_agent_to_group(band_owner, &newcomer_text, band, band_helpers, "")
            .await
            .map_err(|error| error.to_string())?
            .0
        {
            return fail("the local connector refused an add the owner may make".to_string());
        }
        if !remote
            .add_agent_to_group(band_owner, &guest_text, band, band_helpers, &band_token)
            .await
            .map_err(|error| error.to_string())?
            .0
        {
            return fail("the remote connector refused an invited add".to_string());
        }
        alike_lists(
            "the band's member list after the two adds",
            member_list_keys(&local, band_owner, band).await?,
            member_list_keys(&remote, band_owner, band).await?,
        )?;
        for (who, token) in [(newcomer, ""), (guest, band_token.as_str())] {
            let stored_membership = alike(
                "the membership the add stored",
                local
                    .group_membership(band_owner, &who.to_string(), band)
                    .await,
                remote
                    .group_membership(band_owner, &who.to_string(), band)
                    .await,
            )?
            .ok_or_else(|| "the add stored no membership".to_string())?;
            if stored_membership.group_title != "Helper"
                || stored_membership.active_role != band_helpers
                || stored_membership.access_token != token
                || !stored_membership.accept_notices
                || !stored_membership.list_in_profile
                || stored_membership.group_powers != 8
            {
                return fail(format!(
                    "the membership of {who} read back as {stored_membership:?}; the add stores \
                     both flags, the token it was handed, Everyone and the named role, and \
                     selects the named one"
                ));
            }
        }

        // The two role writes, through the pin's: the member takes Helpers and
        // then gives it back. `AddAgentToGroupRole` does not change the title the
        // member shows (`select: false`, 649), so the membership read still names
        // Everyone between the two.
        remote
            .add_agent_to_group_role(band_owner, &band_member_text, band, band_helpers)
            .await
            .map_err(|error| error.to_string())?;
        alike_lists(
            "the roles the band's member holds after the assignment",
            held_role_keys(&local, band_member, band).await?,
            held_role_keys(&remote, band_member, band).await?,
        )?;
        if stored_count(&db, &band_roles(band_member))? != 1 {
            return fail("the assignment stored no role row".to_string());
        }
        remote
            .remove_agent_from_group_role(band_owner, &band_member_text, band, band_helpers)
            .await
            .map_err(|error| error.to_string())?;
        if stored_count(&db, &band_roles(band_member))? != 0 {
            return fail("the removal left the role row".to_string());
        }
        alike_lists(
            "the roles the band's member holds after the removal",
            held_role_keys(&local, band_member, band).await?,
            held_role_keys(&remote, band_member, band).await?,
        )?;

        // The two active-group writes and the two flags, each with the refusal a
        // call for another avatar answers. None of the three is a value the
        // contract carries, so the reads beside them are the witness.
        alike(
            "a title chosen for another",
            local
                .set_agent_active_group_role(band_owner, &newcomer_text, band, Uuid::nil())
                .await,
            remote
                .set_agent_active_group_role(band_owner, &newcomer_text, band, Uuid::nil())
                .await,
        )?;
        alike(
            "a title the member does not hold",
            local
                .set_agent_active_group_role(newcomer, &newcomer_text, band, band_owners)
                .await,
            remote
                .set_agent_active_group_role(newcomer, &newcomer_text, band, band_owners)
                .await,
        )?;
        remote
            .set_agent_active_group_role(newcomer, &newcomer_text, band, Uuid::nil())
            .await
            .map_err(|error| error.to_string())?;
        let titled = alike(
            "the newcomer's membership after the title",
            local
                .group_membership(band_owner, &newcomer_text, band)
                .await,
            remote
                .group_membership(band_owner, &newcomer_text, band)
                .await,
        )?
        .ok_or_else(|| "the newcomer has no membership".to_string())?;
        if titled.active_role != Uuid::nil() || titled.group_title != "Member" {
            return fail(format!("the newcomer's title read back as {titled:?}"));
        }
        alike(
            "an active group chosen for another",
            local
                .set_agent_active_group(band_owner, &newcomer_text, band)
                .await,
            remote
                .set_agent_active_group(band_owner, &newcomer_text, band)
                .await,
        )?;
        remote
            .set_agent_active_group(newcomer, &newcomer_text, band)
            .await
            .map_err(|error| error.to_string())?;
        let active = alike(
            "the newcomer's active membership",
            local.active_membership(newcomer).await,
            remote.active_membership(newcomer).await,
        )?
        .ok_or_else(|| "the newcomer has no active membership".to_string())?;
        if active.group_id != band || active.group_name != "Q751 Band" {
            return fail(format!("the active membership read back as {active:?}"));
        }
        alike(
            "a membership changed for another",
            local
                .update_membership(band_owner, &newcomer_text, band, true, false)
                .await,
            remote
                .update_membership(band_owner, &newcomer_text, band, true, false)
                .await,
        )?;
        remote
            .update_membership(newcomer, &newcomer_text, band, false, true)
            .await
            .map_err(|error| error.to_string())?;
        let flagged = alike(
            "the newcomer's membership after the flags",
            local
                .group_membership(band_owner, &newcomer_text, band)
                .await,
            remote
                .group_membership(band_owner, &newcomer_text, band)
                .await,
        )?
        .ok_or_else(|| "the newcomer has no membership".to_string())?;
        if flagged.accept_notices || !flagged.list_in_profile {
            return fail(format!("the two flags read back as {flagged:?}"));
        }

        // The withdrawal and the eject, both through the pin's. The withdrawal is
        // the invitee's own id and the owner's power alike; the eject removes the
        // membership, every role row and the active group the add made.
        remote
            .remove_agent_to_group_invite(band_owner, band_invite)
            .await
            .map_err(|error| error.to_string())?;
        if alike(
            "the withdrawn invitation",
            local
                .agent_to_group_invite(band_owner, band_invite)
                .await,
            remote
                .agent_to_group_invite(band_owner, band_invite)
                .await,
        )?
        .is_some()
        {
            return fail("the withdrawal left the invitation".to_string());
        }
        remote
            .remove_agent_from_group(band_owner, &guest_text, band)
            .await
            .map_err(|error| error.to_string())?;
        let after_eject = member_list_keys(&local, band_owner, band).await?;
        alike_lists(
            "the band's member list after the eject",
            after_eject.clone(),
            member_list_keys(&remote, band_owner, band).await?,
        )?;
        if after_eject.len() != 3 || after_eject.iter().any(|key| key.agent_id == guest_text) {
            return fail(format!("the eject left {after_eject:?}"));
        }
        if alike(
            "the ejected guest's membership",
            local
                .group_membership(band_owner, &guest_text, band)
                .await,
            remote
                .group_membership(band_owner, &guest_text, band)
                .await,
        )?
        .is_some()
        {
            return fail("the eject left the membership".to_string());
        }

        // Q758's activate answers with exactly these rows, and this is the one
        // read here whose two arms post different keys: the Remote connector's
        // `GetMemberships` (`Remote/GroupsServiceRemoteConnector.cs` 245-271)
        // sends `AgentID`, `ALL=true` and the real `RequestingAgentID`, where
        // the neighbouring `GetMembership` sends no `ALL`, and the Local arm
        // (`Local/GroupsServiceLocalConnectorModule.cs` 298-301) hands the agent
        // text straight to `GroupsService.GetAgentGroupMemberships`
        // (`Service/GroupsService.cs` 817-843), which never reads its
        // `RequestingAgentID` and so answers on `AgentID` alone. Five agents
        // cover the shapes the store holds at this point: two rows across two
        // groups, one row, and the two empties — the guest the eject above
        // removed and an outsider who was never in anything. The count is read
        // off the Local answer first so the two empty lists cannot pass for an
        // agreement.
        for (who, want, name) in [
            (member, 2, "the seeded member, who is in East and in West"),
            (founder, 1, "the founder of East"),
            (band_owner, 1, "the band's owner"),
            (guest, 0, "the guest the eject above removed"),
            (outsider, 0, "the outsider, who is in nothing"),
        ] {
            let rows = group_membership_keys(&local, who).await?;
            if rows.len() != want {
                return fail(format!("{name}: the local connector answered {rows:?}"));
            }
            alike_lists(
                name,
                rows.clone(),
                group_membership_keys(&remote, who).await?,
            )?;
        }

        local.close().await;
        Ok(created)
    })?;
    proxies.finish()?;
    drop(server);

    // The forms the Remote connector posted, in order: the METHOD of every
    // request it made, and the exact body of the ones listed below. A call the
    // connector did not make, or made twice or out of order, is a failure here
    // even when both answers above agree, and the bodies are the pin's
    // insertion order — `GroupsServiceRemoteConnector.cs` 79-455 with
    // `MakeRequest`'s `METHOD` last (711) — rendered by
    // `ServerUtils.BuildQueryString` (355-414), which takes no `=` for an empty
    // value (405-409) and encodes a space as `+`.
    let rows = exchanges(&capture)?;
    let posted: Vec<String> = rows
        .iter()
        .map(|row| {
            row.1
                .split('&')
                .find_map(|term| term.strip_prefix("METHOD="))
                .unwrap_or("")
                .to_string()
        })
        .collect();
    let expected = [
        // The record by id and by name. A zero id with no name, and an empty
        // name, send nothing (138-139, 144).
        "GETGROUP",
        "GETGROUP",
        // The nine search queries.
        "FINDGROUPS",
        "FINDGROUPS",
        "FINDGROUPS",
        "FINDGROUPS",
        "FINDGROUPS",
        "FINDGROUPS",
        "FINDGROUPS",
        "FINDGROUPS",
        "FINDGROUPS",
        // The seeded roles, and the role members of a member and of an outsider.
        "GETGROUPROLES",
        "GETROLEMEMBERS",
        "GETROLEMEMBERS",
        // The create's three roles, its record and its search.
        "GETGROUPROLES",
        "GETGROUP",
        "FINDGROUPS",
        // The update, the three role calls and the two refusals by power, each
        // read back by both connectors.
        "PUTGROUP",
        "GETGROUP",
        "PUTROLE",
        "GETGROUPROLES",
        "PUTROLE",
        "REMOVEROLE",
        "GETGROUPROLES",
        "PUTROLE",
        "PUTROLE",
        "REMOVEROLE",
        "GETGROUPROLES",
        // The update of a group with no row, which is the second answer the two
        // connectors give differently. The empty search sends nothing (160-161).
        "PUTGROUP",
        // The created record, read once more for the evidence file.
        "GETGROUP",
        // Q750's sixteen. A write through the Local connector posts nothing, so
        // each ban list the run reads back is a single request here.
        "GETBANS",
        "GETBANS",
        "BAN",
        "GETBANS",
        "GETBANS",
        "BAN",
        "BAN",
        "BAN",
        "GETBANS",
        "BAN",
        "ADDNOTICE",
        "ADDNOTICE",
        "GETNOTICES",
        "GETNOTICES",
        "GETNOTICES",
        "GETNOTICES",
        // Q751's forty-one, in the order the block above makes them: the two
        // member lists and the two role lists the seeded reads answer, the
        // owner's membership and the zero-group one, the seeded invitation and
        // an absent id; then the ten refusals, four of them an add and two an
        // invitation; then the two adds and the three reads back of them; then
        // the two role writes with the role list read between them; then the
        // three active-group writes, the newcomer's title and the active
        // membership; then the two flag writes with the read between them; and
        // finally the withdrawal, the eject and the three reads back of them.
        "GETGROUPMEMBERS",
        "GETGROUPMEMBERS",
        "GETAGENTROLES",
        "GETAGENTROLES",
        "GETMEMBERSHIP",
        "GETMEMBERSHIP",
        "INVITE",
        "INVITE",
        "ADDAGENTTOGROUP",
        "ADDAGENTTOGROUP",
        "ADDAGENTTOGROUP",
        "ADDAGENTTOGROUP",
        "INVITE",
        "INVITE",
        "AGENTROLE",
        "AGENTROLE",
        "REMOVEAGENTFROMGROUP",
        "INVITE",
        "ADDAGENTTOGROUP",
        "GETGROUPMEMBERS",
        "GETMEMBERSHIP",
        "GETMEMBERSHIP",
        "AGENTROLE",
        "GETAGENTROLES",
        "AGENTROLE",
        "GETAGENTROLES",
        "SETACTIVE",
        "SETACTIVE",
        "SETACTIVE",
        "GETMEMBERSHIP",
        "SETACTIVE",
        "SETACTIVE",
        "GETMEMBERSHIP",
        "UPDATEMEMBERSHIP",
        "UPDATEMEMBERSHIP",
        "GETMEMBERSHIP",
        "INVITE",
        "INVITE",
        "REMOVEAGENTFROMGROUP",
        "GETGROUPMEMBERS",
        "GETMEMBERSHIP",
        // Q758's five: the row list one activate answers with, read once per
        // agent above. Each is a `GETMEMBERSHIP` carrying `ALL=true`, which no
        // request above posts — `GetMembership` sends no `ALL` key at all.
        "GETMEMBERSHIP",
        "GETMEMBERSHIP",
        "GETMEMBERSHIP",
        "GETMEMBERSHIP",
        "GETMEMBERSHIP",
    ];
    if posted != expected {
        return Err(format!(
            "the connector posted {} requests {posted:?}; expected {} {expected:?}",
            posted.len(),
            expected.len()
        ));
    }
    let zero = Uuid::nil().to_string();
    for (index, form) in [
        (
            0,
            format!("GroupID={east}&RequestingAgentID={zero}&METHOD=GETGROUP"),
        ),
        (
            1,
            format!("Name=East&RequestingAgentID={zero}&METHOD=GETGROUP"),
        ),
        (
            2,
            format!("Query=East&RequestingAgentID={zero}&METHOD=FINDGROUPS"),
        ),
        (
            11,
            format!("GroupID={east}&RequestingAgentID={zero}&METHOD=GETGROUPROLES"),
        ),
        (
            12,
            format!("GroupID={east}&RequestingAgentID={member}&METHOD=GETROLEMEMBERS"),
        ),
        (
            17,
            format!(
                "AllowPublish=True&Charter=The+Q748+charter+v2&FounderID={zero}&FounderUUI&GroupID={created}&GroupName&InsigniaID={}&MaturePublish=True&MembershipFee=750&OpenEnrollment=False&OwnerRoleID={zero}&ServiceLocation&ShownInList=False&MemberCount=0&RoleCount=0&RequestingAgentID={founder}&OP=UPDATE&METHOD=PUTGROUP",
                Uuid::from_u128(0xb3),
            ),
        ),
        (
            19,
            format!(
                "GroupID={created}&RoleID={new_role}&Name=Helpers&Description=The+Q748+role&Title=Helper&Powers=8&RequestingAgentID={founder}&OP=ADD&METHOD=PUTROLE"
            ),
        ),
        (
            21,
            format!(
                "GroupID={created}&RoleID={new_role}&Name=Helpers+renamed&Description=The+Q748+role&Title=Helper&Powers=16&RequestingAgentID={founder}&OP=UPDATE&METHOD=PUTROLE"
            ),
        ),
        (
            22,
            format!(
                "GroupID={created}&RoleID={new_role}&RequestingAgentID={founder}&METHOD=REMOVEROLE"
            ),
        ),
        (
            24,
            format!(
                "GroupID={created}&RoleID={refused_role}&Name=Sneaky&Description=d&Title=t&Powers=8&RequestingAgentID={outsider}&OP=ADD&METHOD=PUTROLE"
            ),
        ),
        (
            28,
            format!(
                "AllowPublish=True&Charter=x&FounderID={zero}&FounderUUI&GroupID={missing}&GroupName&InsigniaID={zero}&MaturePublish=True&MembershipFee=0&OpenEnrollment=True&OwnerRoleID={zero}&ServiceLocation&ShownInList=False&MemberCount=0&RoleCount=0&RequestingAgentID={founder}&OP=UPDATE&METHOD=PUTGROUP"
            ),
        ),
        // Q750's three: the ban the pin's service cast, the lift of both bans at
        // once, and the notice whose four attachment keys the connector sends
        // only because `HasAttachment` is true. The lift's two ids are joined
        // with a comma the connector then encodes — `HttpUtility.UrlEncode` at
        // `ServerUtils.cs` 408 escapes every byte RFC 1738 section 4 leaves
        // out, and the comma is one of them — so the body carries `%2c` and the
        // pin's own handler splits the decoded text back on `,` (571).
        (
            32,
            format!(
                "GroupID={east}&RequestingAgentID={founder}&OP=ADD&AgentIDs={member}&METHOD=BAN"
            ),
        ),
        (
            37,
            format!(
                "GroupID={east}&RequestingAgentID={founder}&OP=DELETE&AgentIDs={member}%2c{third}&METHOD=BAN"
            ),
        ),
        (
            40,
            format!(
                "GroupID={east}&NoticeID={attached_notice}&FromName=Bob&Subject=With+a+file&Message=see+attached&HasAttachment=True&AttachmentType=3&AttachmentName=notes.txt&AttachmentItemID={item}&AttachmentOwnerID={holder}&RequestingAgentID={founder}&METHOD=ADDNOTICE"
            ),
        ),
        // Q751's eleven, the ones whose body carries something the eleven above
        // do not: the member list's two keys and no agent key (273-283), a
        // membership with the conditional `GroupID` present and absent
        // (227-230), an `AccessToken` the add sends empty and so renders as the
        // bare key (196, 405-409), the same key sent whole, the two `AGENTROLE`
        // operations, the two `SETACTIVE` operations, and the two flags as
        // `bool.ToString()` — capitol case, which `HandleUpdateMembership` reads
        // with `bool.Parse` (764) and a text it refuses throws on, answering the
        // dispatcher's `catch` (188) as `REASON=Unknown method`.
        (
            46,
            format!("GroupID={band}&RequestingAgentID={band_owner}&METHOD=GETGROUPMEMBERS"),
        ),
        (
            50,
            format!(
                "AgentID={band_owner_text}&GroupID={band}&RequestingAgentID={band_owner}&METHOD=GETMEMBERSHIP"
            ),
        ),
        (
            51,
            format!(
                "AgentID={band_owner_text}&RequestingAgentID={band_owner}&METHOD=GETMEMBERSHIP"
            ),
        ),
        (
            54,
            format!(
                "AgentID={newcomer}&GroupID={band}&RoleID={band_helpers}&RequestingAgentID={band_member}&AccessToken&METHOD=ADDAGENTTOGROUP"
            ),
        ),
        (
            64,
            format!(
                "AgentID={guest}&GroupID={band}&RoleID={band_helpers}&RequestingAgentID={band_owner}&AccessToken={band_token}&METHOD=ADDAGENTTOGROUP"
            ),
        ),
        (
            68,
            format!(
                "AgentID={band_member}&GroupID={band}&RoleID={band_helpers}&RequestingAgentID={band_owner}&OP=ADD&METHOD=AGENTROLE"
            ),
        ),
        (
            70,
            format!(
                "AgentID={band_member}&GroupID={band}&RoleID={band_helpers}&RequestingAgentID={band_owner}&OP=DELETE&METHOD=AGENTROLE"
            ),
        ),
        (
            74,
            format!(
                "AgentID={newcomer}&GroupID={band}&RoleID={zero}&RequestingAgentID={newcomer}&OP=ROLE&METHOD=SETACTIVE"
            ),
        ),
        (
            77,
            format!(
                "AgentID={newcomer}&GroupID={band}&RequestingAgentID={newcomer}&OP=GROUP&METHOD=SETACTIVE"
            ),
        ),
        (
            80,
            format!(
                "AgentID={newcomer}&GroupID={band}&AcceptNotices=False&ListInProfile=True&RequestingAgentID={newcomer}&METHOD=UPDATEMEMBERSHIP"
            ),
        ),
        (
            84,
            format!(
                "AgentID={guest}&GroupID={band}&RequestingAgentID={band_owner}&METHOD=REMOVEAGENTFROMGROUP"
            ),
        ),
        // Q758's first: the `ALL` key `GetMemberships` (251) sends and
        // `GetMembership` does not, in the insertion order
        // `BuildQueryString` (`Source/OpenSim.Server.Base/ServerUtils.cs`
        // 355-414) walks — it enumerates the dictionary and sorts nothing, so
        // the keys leave in the order 250-252 put them and `MakeRequest`'s
        // `METHOD` last (711).
        (
            87,
            format!(
                "AgentID={member}&ALL=true&RequestingAgentID={member}&METHOD=GETMEMBERSHIP"
            ),
        ),
    ] {
        let row = rows
            .get(index)
            .ok_or_else(|| format!("the capture holds {index} fewer requests than the run made"))?;
        if row.1 != form {
            return Err(format!(
                "request {index} ({}) was {:?}; expected {form:?}",
                posted[index], row.1
            ));
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn alias(run: &std::path::Path) -> Result<(), String> {
    use std::fs;
    use uuid::Uuid;

    const ALIAS: &str = "44444444-4444-4444-8444-444444444444";
    const USER: &str = "55555555-5555-4555-8555-555555555555";
    const UNKNOWN: &str = "66666666-6666-4666-8666-666666666666";

    let mysql_port = crate::ports::alloc_dynamic()?;
    let mysql = start_mysql(mysql_port)?;
    apply_alias_schema(&mysql.name)?;
    insert_alias(&mysql.name, ALIAS, USER)?;
    let port = crate::ports::alloc_dynamic()?;
    let ini = alias_ini(port, mysql_port)?;
    let mut server = start_robust(run, "alias", &ini)?;
    crate::assets::wait_service(&mut server, "alias", port, &run.join("alias-robust.log"))?;
    let alias = Uuid::parse_str(ALIAS).map_err(|error| error.to_string())?;
    let user = Uuid::parse_str(USER).map_err(|error| error.to_string())?;
    let unknown = Uuid::parse_str(UNKNOWN).map_err(|error| error.to_string())?;
    let known_form = format!("VERSIONMIN=1&VERSIONMAX=1&METHOD=getuserforalias&AliasID={alias}");
    wait_direct(port, "/useralias", &known_form, USER)?;
    let capture = run.join("alias.cap");
    let (front, proxies) = proxy(port, &capture)?;
    let client = alias_client(front.port())?;
    proxies.block_on(async {
        if client.user_for_alias(alias).await != Some(user) {
            return Err("the known alias did not return its user".to_string());
        }
        if client.user_for_alias(unknown).await.is_some() {
            return Err("an unknown alias returned a user".to_string());
        }
        Ok(())
    })?;
    proxies.finish()?;
    drop(server);
    drop(mysql);
    let rows = exchanges(&capture)?;
    if rows.len() != 2 {
        return Err(format!("alias lookups sent {} requests", rows.len()));
    }
    let unknown_form =
        format!("VERSIONMIN=1&VERSIONMAX=1&METHOD=getuserforalias&AliasID={unknown}");
    expect_request(&rows[0], "POST /useralias HTTP/", &known_form)?;
    expect_request(&rows[1], "POST /useralias HTTP/", &unknown_form)?;
    expect_mapped(&rows[0].2, "result", Some(USER))?;
    expect_mapped(&rows[1].2, "result", None)?;
    fs::write(run.join("alias-known.xml"), &rows[0].2).map_err(|error| error.to_string())?;
    fs::write(run.join("alias-missing.xml"), &rows[1].2).map_err(|error| error.to_string())?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn wait_direct(port: u16, path: &str, form: &str, id: &str) -> Result<(), String> {
    let started = std::time::Instant::now();
    loop {
        let reply = post_form(port, path, form)?;
        if reply.status == 200
            && reply
                .body
                .windows(id.len())
                .any(|window| window == id.as_bytes())
        {
            return Ok(());
        }
        if started.elapsed() > std::time::Duration::from_secs(30) {
            return Err(format!("{path} did not become ready"));
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

#[cfg(target_os = "linux")]
fn alias_client(port: u16) -> Result<ferroan_region::alias::AliasClient, String> {
    let config = ferroan_config::Config::parse(&format!(
        "[Modules]\nUserAliasServices=RemoteUserAliasServicesConnector\n\
         [UserAliasService]\nUserAliasServerURI=http://127.0.0.1:{port}/\n"
    ))
    .map_err(|error| error.to_string())?;
    ferroan_region::alias::AliasClient::from_config(&config).map_err(|error| error.to_string())
}

#[cfg(target_os = "linux")]
fn alias_ini(port: u16, mysql: u16) -> Result<String, String> {
    // The password stays in the ini file the process reads. It is not logged.
    let connection = format!(
        "Server=127.0.0.1;Port={mysql};Database=ferroan;User ID=ferroan;Password=ferroan;SslMode=None;Pooling=false"
    );
    Ok(format!(
        "[Const]\nBaseHostname=127.0.0.1\nPrivatePort={port}\nPublicPort={port}\n\
         [Startup]\nRegistryLocation=.\nConsoleHistoryFileEnabled=false\n\
         EnableRobustSelfsignedCertSupport=false\n\
         [Network]\nport={port}\nbind_ip_address=127.0.0.1\n\
         [ServiceList]\nUserAliasServiceConnector={port}/OpenSim.Server.Handlers.dll:UserAliasServiceConnector\n\
         [DatabaseService]\nStorageProvider=OpenSim.Data.MySQL.dll:MySQLUserAliasData\n\
         ConnectionString=\"{connection}\"\n\
         [UserAliasService]\n\
         LocalServiceModule=OpenSim.Services.UserAccountService.dll:UserAliasService\n\
         StorageProvider=OpenSim.Data.MySQL.dll:MySQLUserAliasData\n\
         ConnectionString=\"{connection}\"\n\
         Realm=UserAlias\n"
    ))
}

#[cfg(target_os = "linux")]
struct Mysql {
    name: String,
}

#[cfg(target_os = "linux")]
impl Drop for Mysql {
    fn drop(&mut self) {
        let _ = std::process::Command::new("docker")
            .args(["rm", "-f", "-v", &self.name])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}

#[cfg(target_os = "linux")]
fn start_mysql(port: u16) -> Result<Mysql, String> {
    use std::process::{Command, Stdio};
    use std::thread;
    use std::time::Duration;

    let name = format!("ferroan-q377-alias-{}", std::process::id());
    let _ = Command::new("docker")
        .args(["rm", "-f", "-v", &name])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    println!("owner-lookups: starting the alias store");
    let status = Command::new("docker")
        .args([
            "run",
            "-d",
            "--name",
            &name,
            "-e",
            "MYSQL_ROOT_PASSWORD=ferroan",
            "-e",
            "MYSQL_DATABASE=ferroan",
            "-e",
            "MYSQL_USER=ferroan",
            "-e",
            "MYSQL_PASSWORD=ferroan",
            "-p",
            &format!("127.0.0.1:{port}:3306"),
            "mysql:8.4",
            "--character-set-server=utf8mb3",
            "--collation-server=utf8mb3_general_ci",
        ])
        .stdout(Stdio::null())
        .status()
        .map_err(|error| format!("could not run docker: {error}"))?;
    if !status.success() {
        let _ = Command::new("docker")
            .args(["rm", "-f", "-v", &name])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        return Err(format!("docker run exited with {status}"));
    }
    let mysql = Mysql { name: name.clone() };
    for _ in 0..60 {
        let ready = Command::new("docker")
            .args([
                "exec",
                &name,
                "mysqladmin",
                "ping",
                "--protocol=TCP",
                "-h127.0.0.1",
                "-uroot",
                "-pferroan",
                "--silent",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if matches!(ready, Ok(status) if status.success()) {
            return Ok(mysql);
        }
        thread::sleep(Duration::from_secs(1));
    }
    Err("the alias store did not become ready".into())
}

#[cfg(target_os = "linux")]
fn apply_alias_schema(name: &str) -> Result<(), String> {
    let path = crate::http_oracle::reference_root()?
        .join("OpenSim-Tranquillity/Source/OpenSim.Data.MySQL/Resources/UserAlias.migrations");
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("could not read the alias migration: {error}"))?;
    let sql: String = text
        .lines()
        .filter(|line| !line.trim_start().starts_with(':'))
        .collect::<Vec<_>>()
        .join("\n");
    mysql_sql(name, &sql)
}

#[cfg(target_os = "linux")]
fn insert_alias(name: &str, alias: &str, user: &str) -> Result<(), String> {
    mysql_sql(
        name,
        &format!(
            "INSERT INTO UserAlias (AliasID, UserID, Description) VALUES ('{alias}', '{user}', 'owner');\n"
        ),
    )
}

#[cfg(target_os = "linux")]
fn mysql_sql(name: &str, sql: &str) -> Result<(), String> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let mut child = Command::new("docker")
        .args([
            "exec",
            "-i",
            name,
            "mysql",
            "-uroot",
            "-pferroan",
            "ferroan",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("could not run mysql: {error}"))?;
    child
        .stdin
        .take()
        .ok_or("mysql stdin is closed")?
        .write_all(sql.as_bytes())
        .map_err(|error| format!("could not write the alias statement: {error}"))?;
    let output = child
        .wait_with_output()
        .map_err(|error| format!("could not finish mysql: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "the alias statement failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

#[cfg(target_os = "linux")]
fn start_robust(
    run: &std::path::Path,
    name: &str,
    ini: &str,
) -> Result<crate::assets::Owned, String> {
    use std::fs;
    let bin = crate::live::grid_server_binary();
    let empty = run.join(format!("{name}-empty"));
    fs::create_dir_all(&empty).map_err(|error| error.to_string())?;
    let ini_path = run.join(format!("{name}.ini"));
    crate::live::write_secret(&ini_path, ini)?;
    crate::assets::spawn_owned(
        &bin,
        &[
            "--inimaster",
            ini_path.to_str().ok_or("invalid ini path")?,
            "--inidirectory",
            empty.to_str().ok_or("invalid config path")?,
            "--console",
            "basic",
        ],
        bin.parent().ok_or("missing live build")?,
        &run.join(format!("{name}-robust.log")),
        true,
        true,
    )
}

#[cfg(target_os = "linux")]
fn proxy(
    upstream: u16,
    capture: &std::path::Path,
) -> Result<(std::net::SocketAddr, crate::live_proxy::Proxies), String> {
    use std::net::{Ipv4Addr, SocketAddr};

    let front = crate::ports::alloc_dynamic()?;
    let address = |port| SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let (fronts, proxies) = crate::live_proxy::Proxies::start(&[(
        address(front),
        address(upstream),
        capture.to_path_buf(),
    )])?;
    let front = *fronts.first().ok_or("missing owner-lookups proxy")?;
    Ok((front, proxies))
}

#[cfg(target_os = "linux")]
struct Reply {
    status: u16,
    body: Vec<u8>,
}

#[cfg(target_os = "linux")]
fn post_form(port: u16, path: &str, body: &str) -> Result<Reply, String> {
    use std::io::{Read, Write};
    use std::net::{Ipv4Addr, SocketAddr, TcpStream};
    use std::time::Duration;

    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let started = std::time::Instant::now();
    loop {
        match TcpStream::connect_timeout(&address, Duration::from_secs(2)) {
            Ok(mut stream) => {
                stream
                    .set_nodelay(true)
                    .map_err(|error| format!("could not set TCP_NODELAY: {error}"))?;
                stream
                    .set_read_timeout(Some(Duration::from_secs(20)))
                    .map_err(|error| error.to_string())?;
                let request = format!(
                    "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
                     Content-Type: application/x-www-form-urlencoded\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream
                    .write_all(request.as_bytes())
                    .map_err(|error| format!("could not write the service request: {error}"))?;
                let mut bytes = Vec::new();
                stream
                    .read_to_end(&mut bytes)
                    .map_err(|error| format!("could not read the service response: {error}"))?;
                return parse_reply(&bytes);
            }
            Err(error) if started.elapsed() > Duration::from_secs(30) => {
                return Err(format!("could not connect to 127.0.0.1:{port}: {error}"));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

#[cfg(target_os = "linux")]
fn parse_reply(bytes: &[u8]) -> Result<Reply, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "service reply is not utf-8")?;
    let (head, body) = text
        .split_once("\r\n\r\n")
        .ok_or("service reply has no body")?;
    let status = head
        .split_whitespace()
        .nth(1)
        .and_then(|text| text.parse().ok())
        .ok_or("service reply has no status")?;
    Ok(Reply {
        status,
        body: body.as_bytes().to_vec(),
    })
}

#[cfg(target_os = "linux")]
fn exchanges(capture: &std::path::Path) -> Result<Vec<(String, String, Vec<u8>)>, String> {
    use ferroan_capture::Kind;

    let records = crate::grid::ferrobot_capture::http_records(&[capture.to_path_buf()])?;
    if records.len() % 2 != 0 {
        return Err("an owner-lookups exchange is incomplete".to_string());
    }
    let mut rows = Vec::new();
    for pair in records.chunks(2) {
        if pair[0].kind != Kind::HttpRequest || pair[1].kind != Kind::HttpResponse {
            return Err("unexpected owner-lookups capture record".to_string());
        }
        let line = request_line(&pair[0].bytes)?;
        let request = http_body(&pair[0].bytes)?;
        let response = http_body(&pair[1].bytes)?;
        rows.push((
            line,
            std::str::from_utf8(request)
                .map_err(|_| "owner-lookups request is not utf-8")?
                .to_owned(),
            response.to_vec(),
        ));
    }
    Ok(rows)
}

#[cfg(target_os = "linux")]
fn request_line(bytes: &[u8]) -> Result<String, String> {
    let end = bytes
        .windows(2)
        .position(|window| window == b"\r\n")
        .ok_or("owner-lookups request has no request line")?;
    std::str::from_utf8(&bytes[..end])
        .map_err(|_| "owner-lookups request line is not utf-8".to_string())
        .map(str::to_owned)
}

#[cfg(target_os = "linux")]
fn http_body(bytes: &[u8]) -> Result<&[u8], String> {
    bytes
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .map(|index| &bytes[index + 4..])
        .ok_or_else(|| "missing HTTP headers".to_string())
}

#[cfg(target_os = "linux")]
fn expect_request(row: &(String, String, Vec<u8>), path: &str, form: &str) -> Result<(), String> {
    if !row.0.starts_with(path) || row.1 != form {
        return Err(format!("owner-lookups request was not {path}"));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn expect_mapped(body: &[u8], key: &str, id: Option<&str>) -> Result<(), String> {
    use ferroan_http::Field;

    let text = std::str::from_utf8(body).map_err(|_| "owner-lookups reply is not utf-8")?;
    let reply = ferroan_http::parse_xml_response(text).map_err(|error| error.to_string())?;
    match (reply.get(key), id) {
        (Some(Field::Map(map)), Some(id)) => {
            let present = map.values().any(|value| match value {
                Field::Str(text) => text == id,
                _ => false,
            }) || text.contains(id);
            if present && text.contains(id) {
                Ok(())
            } else {
                Err("owner-lookups reply did not name the id".into())
            }
        }
        (Some(Field::Map(_)), None) => Err("owner-lookups reply was a record".into()),
        (Some(_), None) => {
            if text.to_ascii_lowercase().contains("null") {
                Ok(())
            } else {
                Err("owner-lookups miss was not null".into())
            }
        }
        _ => Err("owner-lookups reply had no result".into()),
    }
}
