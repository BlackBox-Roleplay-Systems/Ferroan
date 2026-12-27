// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The region's owner-name worker (Q368, P4.F3.4a): one task drains the frame's
//! owner-name queue and runs the lookup `llTextBox`'s send is gated on, because
//! the frame thread does no I/O (D39).
//!
//! The pin resolves that identity inside the send it is about to make:
//! `LSLSystemAPI.llTextBox` (`Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 1786
//! at Pin10 `7dbaf74dd6`) calls the six-argument
//! `DialogModule.SendTextBoxToUser`, which sends only when
//! `DialogModule.GetOwnerName` answers true
//! (`Source/OpenSim.Region.CoreModules/Avatar/Dialog/DialogModule.cs`
//! 165-178) and which runs `SceneObjectPart.GetOwnerName` (6217-6225) into
//! `SceneObjectGroup.GetOwnerName`
//! (`Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs` 6973-6998).
//! The pin blocks on that inside its pool thread. Ferroan's frame thread may
//! not, so the send leaves the frame as a
//! [`ferroan_scene::owner_names::OwnerNameJob`] carrying the text box it defers
//! and comes back through [`TerrainFrame::owner_name_resolved`], the shape
//! Q484b's account queue already runs (`account_drive.rs`) and on a queue of its
//! own for the reason `docs/limits/region.owner-name-jobs.md` records.
//!
//! # The two legs
//!
//! [`OwnerNameReach`] is the pin's `GetOwnerName`, and it keeps the pin's own
//! shape including its two ways of answering false:
//!
//! - `RootPart.OwnerID.Equals(RootPart.GroupID)` is the whole test at 6977 —
//!   there is **no** non-nil half, so a root whose owner and group are both the
//!   zero key takes this leg and the individual leg never sees it. The leg is
//!   the XML-RPC groups module's `GetGroupRecord(UUID)`
//!   (`Source/OpenSim.Region.OptionalModules/Avatar/XmlRpcGroups/GroupsModule.cs`
//!   820-823), which is
//!   `m_groupData.GetGroupRecord(UUID.Zero, GroupID, null)`: a record answers an
//!   empty first name and the group's name as the last (6985-6986), and a null
//!   record or a null module falls through to the two empty strings and false at
//!   6995-6997 with **no** account leg behind it.
//! - the individual leg is `UserManagementModule.GetUserName(OwnerID, out, out)`
//!   (`Source/OpenSim.Region.CoreModules/Framework/UserManagement/
//!   UserManagementModule.cs` 406-418), which is `GetUser`'s pair and
//!   `!IsUnknownUser` (990-1001, 1081). `GetUser`'s account leg is
//!   `m_userAccountService.GetUserAccount(scopeID, uuid)` (1024), and its
//!   awaiting-resident escape (1036-1037, 1106-1109) needs a cached local
//!   resident with `HasGridUserTried` false, which no first call can be — so the
//!   leg answers the account's two names, and false when the service answers no
//!   account.
//!
//! Neither leg reads the presence, which is what the review's FIX turned on: an
//! owner who is offline, and an owner who is a group, both send.
//!
//! Two divergences are recorded rather than hidden. The individual leg's
//! hypergrid branch — `GetUser`'s `m_gridUserService.GetGridUserInfo`
//! (1040-1077), whose non-local answer rewrites the first name to
//! `first.last` and the last to `@host:port` — has no Ferroan client here, so a
//! resident of another grid answers false and sends nothing. And the pin
//! dereferences `m_scene.UserManagementModule` (6992) and `m_userAccountService`
//! (1024) unguarded, which is a null-reference fault in a region without the
//! module; [TB454](../../../docs/tranquillity-bugs/tb454-getownername-dereferences-a-null-usermanagementmodule.md)
//! and [TB426](../../../docs/tranquillity-bugs/tb426-getuser-reads-the-account-service-unguarded.md)
//! record both, and [D-Q368](../../../docs/decisions/D-Q368-the-text-box-owner-name-leaves-the-frame.md)
//! the divergence the reach keeps.
//!
//! # The queue
//!
//! `OWNER_NAME_JOBS` jobs are accepted and untaken, and the frame refuses a
//! job past the depth on `region.owner-name-jobs` and answers it the way a
//! lookup miss is answered: no send, and the script's 1 s at 1787 still due.
//! Shutdown aborts the task, as it aborts the account and notecard workers: a
//! lookup in flight is abandoned and its text box is left unsent, which is the
//! pin's own null-client case and not a new observable.

use std::sync::Arc;

use ferroan_scene::TerrainFrame;
use ferroan_scene::owner_names::{OwnerNameFuture, OwnerNameInbox, OwnerNames};
use uuid::Uuid;

use crate::grid;
use crate::groups::GroupsClient;

/// Spawn the one owner-name worker. The inbox comes from
/// [`TerrainFrame::owner_name_inbox`] and `names` is the region's owner-identity
/// reach, the same `Arc` the frame holds. The drain ends when the frame drops
/// its sender, as every drive's does.
pub fn spawn(
    frame: Arc<TerrainFrame>,
    inbox: OwnerNameInbox,
    names: Arc<dyn OwnerNames>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        run(frame, inbox, names).await;
    })
}

async fn run(frame: Arc<TerrainFrame>, mut inbox: OwnerNameInbox, names: Arc<dyn OwnerNames>) {
    while let Some(job) = inbox.recv().await {
        let answer = names.owner_name(job.scope, job.owner, job.group).await;
        if let Err(error) = frame.owner_name_resolved(job, answer) {
            tracing::warn!("ferroan-region: the owner-name answer was not posted: {error}");
        }
    }
}

/// The pin's `SceneObjectGroup.GetOwnerName` group test (6977 at Pin10):
/// `RootPart.OwnerID.Equals(RootPart.GroupID)` and nothing else. There is no
/// non-nil half, so a root whose owner and group are both the zero key takes the
/// group leg and the account is never read for it.
fn group_owned(owner: Uuid, group: Uuid) -> bool {
    owner == group
}

/// The group leg (6977-6990): the XML-RPC groups module's `GetGroupRecord(UUID)`
/// (`Source/OpenSim.Region.OptionalModules/Avatar/XmlRpcGroups/GroupsModule.cs`
/// 820-823), which passes `UUID.Zero` as the requesting agent and `null` as the
/// name, so the remote form carries the id alone — its connector adds a `GroupID`
/// key only for a non-zero id and a `Name` key only for a non-empty one
/// (`XmlRpcGroupsServicesConnectorModule.cs` 348-358). A record's `GroupName` is
/// the last name the pin writes and its first name is empty (6985-6986); a null
/// record answers false, and so does an `Err`, which the pin's connector would
/// have thrown past its caller.
async fn group_name(groups: &GroupsClient, group: Uuid) -> Option<String> {
    match groups.group_record(Uuid::nil(), group, None).await {
        Ok(Some(record)) => Some(record.group_name),
        Ok(None) => None,
        Err(error) => {
            tracing::warn!(group = %group, "grid group record lookup failed: {error}");
            None
        }
    }
}

/// The individual leg (`UserManagementModule.cs` 406-418 over 990-1001, 1081):
/// the account's two names, and false when the service answers no account. The
/// connector's catch is the pin's own — a failed call logs and hands its caller
/// null — so an `Err` here logs and answers false like a miss, and the reply
/// body is not logged, as `grid`'s other account calls do not log it.
async fn account_name(uri: &str, scope: Uuid, owner: Uuid) -> Option<(String, String)> {
    match grid::account_name(uri, scope, owner).await {
        Ok(pair) => pair,
        Err(error) => {
            tracing::warn!(scope = %scope, owner = %owner, "grid account lookup failed: {error}");
            None
        }
    }
}

/// The groups connector behind [`OwnerNameReach`], so a test can seed the group
/// leg without a store or a grid behind it. Crate-private: the region installs
/// the concrete reach and nothing outside names this.
pub(crate) trait GroupRecords: Send + Sync {
    /// The record's `GroupName` for one group, or none.
    fn group_name(&self, group: Uuid) -> OwnerNameFuture<'_, Option<String>>;
}

/// The user-account service behind [`OwnerNameReach`], seamed the same way.
pub(crate) trait AccountRecords: Send + Sync {
    /// The account's pair for one resident, or none.
    fn account_name(
        &self,
        scope: Uuid,
        owner: Uuid,
    ) -> OwnerNameFuture<'_, Option<(String, String)>>;
}

/// [`GroupsClient`] behind [`GroupRecords`].
struct RegionGroups {
    groups: GroupsClient,
}

impl GroupRecords for RegionGroups {
    fn group_name(&self, group: Uuid) -> OwnerNameFuture<'_, Option<String>> {
        Box::pin(async move { group_name(&self.groups, group).await })
    }
}

/// The region's account URI behind [`AccountRecords`].
struct GridAccount {
    uri: String,
}

impl AccountRecords for GridAccount {
    fn account_name(
        &self,
        scope: Uuid,
        owner: Uuid,
    ) -> OwnerNameFuture<'_, Option<(String, String)>> {
        let uri = self.uri.clone();
        Box::pin(async move { account_name(&uri, scope, owner).await })
    }
}

/// The region's owner-identity reach (Q368): the pin's
/// `SceneObjectGroup.GetOwnerName` over the two clients the region already has.
///
/// A leg whose client is not installed answers false, which is the pin's own
/// null-module and null-service shape: `SceneObjectGroup.cs` 6980's
/// `groups is not null` and 6992's unguarded `m_scene.UserManagementModule` are
/// the same branch seen from either side, and a region with no
/// `[UserAccountService] UserAccountServerURI` has the pin's null
/// `World.UserAccountService` at 1024.
#[derive(Clone)]
pub struct OwnerNameReach {
    groups: Option<Arc<dyn GroupRecords>>,
    account: Option<Arc<dyn AccountRecords>>,
}

impl OwnerNameReach {
    /// The reach a region start installs: the groups connector while its setup
    /// gates answered, and the `[UserAccountService] UserAccountServerURI` when
    /// it is set. Neither half is installed when the region has none — the empty
    /// URI as [`LaneAccountNames::new`](crate::grid::LaneAccountNames::new) reads
    /// it, the connector by [`GroupsClient::registered`], which is the pin's
    /// `AddRegion` (100-108) test — and a region with neither has the pin's null
    /// groups module and null user-management module and spends no request.
    pub fn new(groups: Option<&GroupsClient>, account_uri: Option<&str>) -> Self {
        Self {
            // `registered` is 6980's `groups is not null` read from this side:
            // the pin's `AddRegion` (100-108) registers the connector only while
            // `m_Enabled`, and `Initialise` sets that after `Init` completes
            // (84-85). An unregistered client answers `group_record` with `None`
            // and spends no request, so a leg built on one could never answer —
            // and keeping it would make `installed` true for a region the pin
            // holds no groups module for, which is the reach installed for no
            // reason and the frame's false branch never reached.
            groups: groups.filter(|groups| groups.registered()).map(|groups| {
                Arc::new(RegionGroups {
                    groups: groups.clone(),
                }) as Arc<dyn GroupRecords>
            }),
            account: account_uri.filter(|uri| !uri.is_empty()).map(|uri| {
                Arc::new(GridAccount {
                    uri: uri.to_owned(),
                }) as Arc<dyn AccountRecords>
            }),
        }
    }

    /// Whether either leg can answer. A reach with neither is the pin's
    /// no-module-and-no-service region, and a start that finds one installs no
    /// reach at all rather than one that answers false on every job.
    pub fn installed(&self) -> bool {
        self.groups.is_some() || self.account.is_some()
    }
}

impl OwnerNames for OwnerNameReach {
    fn owner_name(
        &self,
        scope: Uuid,
        owner: Uuid,
        group: Uuid,
    ) -> OwnerNameFuture<'_, Option<(String, String)>> {
        Box::pin(async move {
            if group_owned(owner, group) {
                // 6977-6997: the group leg, and no account leg behind it. The
                // first name is empty and the group's name is the last, which
                // is what `SendTextBoxRequest` (13463-13464) writes.
                let last = match &self.groups {
                    Some(groups) => groups.group_name(group).await,
                    None => None,
                };
                return last.map(|last| (String::new(), last));
            }
            match &self.account {
                Some(account) => account.account_name(scope, owner).await,
                None => None,
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCOPE: Uuid = Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_0368_0021);
    const OWNER: Uuid = Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_0368_0022);
    const GROUP: Uuid = Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_0368_0023);

    /// A reach that holds one group and one account and answers false for
    /// anything else, and records which leg each call took.
    ///
    /// Four gates, each standing for a way `owner_name` could get the pin wrong
    /// and still answer something:
    ///
    /// - the group leg is taken only when `owner == group`, so a dispatch that
    ///   inverted the test reads as the account's pair rather than as
    ///   `("", group name)`.
    /// - the group leg reads **no** account, so a reach that fell through to it
    ///   on a missing record — the pin does not, at 6983-6997 — reads as the
    ///   account's pair instead of false. The seeded account is present in
    ///   every case so that fall-through would be visible.
    /// - the individual leg reads **no** group, so a dispatch that took the
    ///   group leg for every root reads as the group's name for a resident.
    /// - the scope rides the account call, so a `owner_name` that lost it reads
    ///   as a miss: the seeded account answers only for `SCOPE`, and the pin's
    ///   `GetUserAccount` takes the scope as its first argument (1024).
    #[derive(Default)]
    struct Seeded {
        group: Option<String>,
        account: Option<(String, String)>,
        group_calls: std::sync::atomic::AtomicUsize,
        account_calls: std::sync::atomic::AtomicUsize,
        scoped: std::sync::atomic::AtomicBool,
    }

    impl GroupRecords for Seeded {
        fn group_name(&self, group: Uuid) -> OwnerNameFuture<'_, Option<String>> {
            use std::sync::atomic::Ordering;
            self.group_calls.fetch_add(1, Ordering::SeqCst);
            let answer = match (group == GROUP, &self.group) {
                (true, Some(name)) => Some(name.clone()),
                _ => None,
            };
            Box::pin(std::future::ready(answer))
        }
    }

    impl AccountRecords for Seeded {
        fn account_name(
            &self,
            scope: Uuid,
            owner: Uuid,
        ) -> OwnerNameFuture<'_, Option<(String, String)>> {
            use std::sync::atomic::Ordering;
            self.account_calls.fetch_add(1, Ordering::SeqCst);
            self.scoped.store(scope == SCOPE, Ordering::SeqCst);
            let answer = match (scope == SCOPE, owner == OWNER) {
                (true, true) => self.account.clone(),
                _ => None,
            };
            Box::pin(std::future::ready(answer))
        }
    }

    /// A reach over one `Seeded`, both legs of it the same object, so the
    /// counters and the values an assertion reads are the same pair of cells.
    /// Each flag is the leg the reach installs: a leg left out is the region
    /// that has no groups connector or no account URI.
    fn seeded(
        seed: Seeded,
        with_group: bool,
        with_account: bool,
    ) -> (Arc<OwnerNameReach>, Arc<Seeded>) {
        let seed = Arc::new(seed);
        let reach = Arc::new(OwnerNameReach {
            groups: with_group.then(|| Arc::clone(&seed) as Arc<dyn GroupRecords>),
            account: with_account.then(|| Arc::clone(&seed) as Arc<dyn AccountRecords>),
        });
        (reach, seed)
    }

    /// The pin's group test (6977), including the both-nil case its missing
    /// non-nil half allows: `RootPart.OwnerID.Equals(RootPart.GroupID)` is the
    /// whole of it, so a root owned by nobody and in no group takes the group
    /// leg and the account is never read.
    #[test]
    fn the_group_test_is_equality_and_nothing_else() {
        assert!(
            group_owned(GROUP, GROUP),
            "6977's test read as requiring a non-nil key"
        );
        assert!(
            group_owned(Uuid::nil(), Uuid::nil()),
            "a both-nil root did not take the group leg 6977 gives it"
        );
        assert!(
            !group_owned(OWNER, GROUP),
            "a resident-owned root took the group leg"
        );
    }

    /// A group-owned root answers an empty first name and the group's name as
    /// the last: `SceneObjectGroup.cs` 6985-6986, the pair
    /// `SendTextBoxRequest` (13463-13464) writes. The individual leg is not
    /// read, and the seeded account is installed beside it so that a dispatch
    /// which fell through would be visible rather than merely absent.
    #[tokio::test]
    async fn a_group_owned_root_answers_the_empty_first_name_and_the_group_name() {
        let seed = Seeded {
            group: Some("Test Group".to_owned()),
            account: Some(("Nora".to_owned(), "Present".to_owned())),
            ..Seeded::default()
        };
        let (reach, seed) = seeded(seed, true, true);

        let answer = reach.owner_name(SCOPE, GROUP, GROUP).await;

        assert_eq!(
            answer,
            Some((String::new(), "Test Group".to_owned())),
            "6985-6986's pair did not come back for a group-owned root"
        );
        assert_eq!(
            seed.group_calls.load(std::sync::atomic::Ordering::SeqCst),
            1
        );
        assert_eq!(
            seed.account_calls.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "the group leg read the account, which 6983-6997 does not do"
        );
    }

    /// A group the record does not answer sends nothing and does **not** fall
    /// through to the account: 6983-6997 returns false when `GetGroupRecord`
    /// answers null or the module is null, and the account leg is behind the
    /// `else` of the owner-equals-group test, not behind this one.
    #[tokio::test]
    async fn a_group_with_no_record_answers_false_and_not_the_account() {
        let seed = Seeded {
            group: None,
            account: Some(("Nora".to_owned(), "Present".to_owned())),
            ..Seeded::default()
        };
        let (reach, seed) = seeded(seed, true, true);

        let answer = reach.owner_name(SCOPE, GROUP, GROUP).await;

        assert_eq!(
            answer, None,
            "a missing group record answered instead of 6995-6997's false"
        );
        assert_eq!(
            seed.account_calls.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "the group leg fell through to the account, which the pin does not do"
        );
    }

    /// A resident-owned root answers the account's pair, and the group leg is
    /// not read: the pin's `else` at 6991-6992. The scope is `SCOPE`, which the
    /// seeded account answers only for.
    #[tokio::test]
    async fn an_individual_root_answers_the_accounts_pair() {
        let seed = Seeded {
            group: Some("Test Group".to_owned()),
            account: Some(("Nora".to_owned(), "Present".to_owned())),
            ..Seeded::default()
        };
        let (reach, seed) = seeded(seed, true, true);

        let answer = reach.owner_name(SCOPE, OWNER, GROUP).await;

        assert_eq!(
            answer,
            Some(("Nora".to_owned(), "Present".to_owned())),
            "1024's account pair did not come back for a resident-owned root"
        );
        assert_eq!(
            seed.group_calls.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "the individual leg read the group, which 6991-6992's else does not do"
        );
        assert!(
            seed.scoped.load(std::sync::atomic::Ordering::SeqCst),
            "the account call lost the scope, which 1024's first argument carries"
        );
    }

    /// An account the service does not answer sends nothing: `GetUser`'s
    /// `!IsUnknownUser` at 1081 over a null `GetUserAccount` (1024-1035), and
    /// the awaiting-resident escape (1106-1109) unreachable on a first call.
    #[tokio::test]
    async fn an_account_the_service_does_not_hold_answers_false() {
        let (reach, _seed) = seeded(Seeded::default(), false, true);

        let answer = reach.owner_name(SCOPE, OWNER, GROUP).await;

        assert_eq!(
            answer, None,
            "1081's false did not come back for an unknown user"
        );
    }

    /// A region with neither client installs no reach, and a reach built over
    /// one missing leg answers false for that leg alone: 6980's `groups is not
    /// null` and the null `World.UserAccountService` at 1024. The group leg's
    /// miss does not borrow the account's client, and the account's miss does
    /// not borrow the group's.
    #[tokio::test]
    async fn a_missing_client_answers_its_own_leg_false_and_no_other() {
        let (no_groups, _) = seeded(Seeded::default(), false, true);
        assert_eq!(
            no_groups.owner_name(SCOPE, GROUP, GROUP).await,
            None,
            "a region with no groups connector answered the group leg"
        );
        assert!(
            no_groups.installed(),
            "a reach with an account leg read as uninstalled"
        );

        let (no_account, _) = seeded(Seeded::default(), true, false);
        assert_eq!(
            no_account.owner_name(SCOPE, OWNER, GROUP).await,
            None,
            "a region with no account URI answered the individual leg"
        );
        assert!(no_account.installed());

        let (neither, _) = seeded(Seeded::default(), false, false);
        assert!(
            !neither.installed(),
            "a reach with no client read as installed, which would install a reach that \
             answers false on every job"
        );
        assert_eq!(neither.owner_name(SCOPE, GROUP, GROUP).await, None);
        assert_eq!(neither.owner_name(SCOPE, OWNER, GROUP).await, None);
    }

    /// An empty account URI is not installed, as
    /// [`LaneAccountNames::new`](crate::grid::LaneAccountNames::new) reads it:
    /// the region has the pin's null `World.UserAccountService` at 1024 and
    /// spends no request on it. A URI is installed and the reach reads as
    /// installed beside it.
    #[test]
    fn an_empty_account_uri_installs_no_leg() {
        let none = OwnerNameReach::new(None, Some(""));
        assert!(
            !none.installed(),
            "an empty account URI installed a leg, which would spend a request on no service"
        );

        let uri = OwnerNameReach::new(None, Some("http://127.0.0.1:9000/"));
        assert!(uri.installed(), "a set account URI installed no leg");
    }

    /// The groups leg's own gate, both sides of it: `SceneObjectGroup.cs` 6980's
    /// `groups is not null`, which the pin's `AddRegion` (100-108) reads off
    /// `m_Enabled` and `Initialise` sets once `Init` completes (84-85). A
    /// connector that answered no setup gate installs no leg — it answers
    /// `group_record` with `None` and spends no request, so a leg built on one
    /// could never answer, and keeping it would make `installed` true for every
    /// region and leave the start's guard a formality. A connector that did
    /// answer installs one.
    ///
    /// Both sides are in one test because a registered-only half would pass for
    /// the wrong reason: the shipped default is unregistered, so without the
    /// first half the second proves nothing about the gate. The remote
    /// connector's gates are configuration alone — `from_config` builds its
    /// source and opens no connection — so neither side needs a service behind
    /// it.
    #[test]
    fn a_groups_connector_installs_its_leg_only_when_it_answered_its_gates() {
        let shipped = GroupsClient::default();
        assert!(
            !shipped.registered(),
            "the shipped default read as a connector that answered its setup gates"
        );
        assert!(
            !OwnerNameReach::new(Some(&shipped), None).installed(),
            "an unregistered groups connector installed a leg that can never answer"
        );

        let config = ferroan_config::Config::parse(
            "[Groups]\nEnabled=true\nModule=Groups Module V2\n\
             ServicesConnectorModule=Groups Remote Service Connector\n\
             GroupsServerURI=http://127.0.0.1:9000/\n",
        )
        .expect("the remote groups configuration parses");
        let groups = GroupsClient::from_config(&config).expect("the connector answered its gates");
        assert!(
            groups.registered(),
            "the configuration produced no registered connector, so the assertion \
             below would pass for the wrong reason"
        );
        assert!(
            OwnerNameReach::new(Some(&groups), None).installed(),
            "a registered groups connector installed no leg"
        );
    }
}
