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
// Admission follows Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs,
// Source/OpenSim.Region.Framework/Scenes/{Scene,Scene.Permissions}.cs,
// Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/UserAccounts/UserAccountCache.cs,
// and Source/OpenSim.Framework/ExpiringCacheOS.cs at Tranquillity
// c401bceecd1684832ae8ba86a31b5ee01a4ded7b.
// The viewer-god flag follows Source/OpenSim.Region.Framework/Scenes/GodController.cs,
// the GodController construction and `IsViewerUIGod` in
// Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs, and the
// handler-less `IsEstateManager` default (926–938) in
// Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs at Tranquillity
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a; that file is identical at
// c401bceecd1684832ae8ba86a31b5ee01a4ded7b, where the admission row above
// cites it.
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Who may enter a full region.
//!
//! At pin `c401bceecd`, `Scene.CheckLandPositionAccess` returns true for
//! `Permissions.IsGod` and `Permissions.IsEstateManager` before the root-agent
//! count. Secure startup requires every listed module to be available (D75).
//! If the region starts without the default handler, empty callbacks admit
//! ordinary agents. Disabling server-side object permissions grants the bypass
//! to non-nil users.
//! `DefaultPermissionsModule.IsEstateManager` is
//! `EstateSettings.IsEstateManagerOrOwner`. `IsGod` is `IsAdministrator`: a
//! nil user is never an administrator; the estate owner and managers are gods
//! only when `region_owner_is_god` or `region_manager_is_god` is set; a grid
//! god is an account whose `UserLevel` is at least 200 when `allow_grid_gods`
//! is set. Presence is absent at login, so the account service is the level
//! source (`GodController.UserLevel` is that same account level once a
//! presence exists). `force_grid_gods_only` forces `allow_grid_gods` and
//! leaves the owner and manager god flags off. `implicit_gods` does not
//! affect this check.
//!
//! C# does not cap the bypass. The extra roots past `region.root-agents`
//! share one pool of one estate owner plus `Constants.MaxEstateManagers`.
//!
//! The viewer-god flag (Q386) follows `GodController` separately from the
//! admission gate: `CalcRightsGodLevel` builds the rights level from the
//! folded flags, the account level and the estate identities, and the
//! constructor's `automatic_gods` without `implicit_gods` fills the initial
//! `viewergodlevel` that `IsViewerUIGod` reads. C# fetches the account for
//! every presence, estate staff included (`ScenePresence.cs` 1208–1218), and
//! the account level applies to every agent, so the fetch gate admits estate
//! staff too. The GodController reads the config keys itself, with or
//! without the permissions module (`GodController.cs` 74–112), so the folded
//! flags and `automatic_gods`/`implicit_gods` reach this path ungated; with
//! no module registered `Permissions.IsEstateManager` finds no handler and
//! answers true for every agent (`Scene.Permissions.cs` 926–938), so
//! `region_manager_is_god` with `automatic_gods` makes every agent a viewer
//! god there, as the pin does. [`Self::god_controller`] builds that
//! controller at the attach and the frame carries it on the viewer's link, so
//! the flag the hide checks read moves with the viewer's own toggle (Q858).
//! [`Self::is_god_mode`] is the constructor's other flag,
//! `ScenePresence.IsGod`, the one the god mark reads in the pin
//! (`LandManagementModule.cs` 2398) and the force owner does not (1731 reads
//! `Permissions.IsGod`, [`Self::is_administrator`]); it stays at the
//! constructor's value, the mark no longer reads it, and the child `GodData`
//! sync stays unported.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use uuid::Uuid;

use crate::config::{RegionConfig, StaffPermissions};
use ferroan_scene::{
    EstateAccessListDelta, EstateBansDelta, EstateDeltaSend, EstateExperienceDeltaSend,
    EstateExperienceListDelta, EstateFanOut, EstateGroupsDelta, EstateManagersReply,
    MAX_ESTATE_MANAGERS,
};
use tokio::time::{Duration, Instant};

/// `PermissionsModule.IsGridAdministrator` compares with this level.
pub const GOD_USER_LEVEL: i32 = 200;

/// One estate owner plus [`MAX_ESTATE_MANAGERS`]. Grid gods share the pool.
pub const ROOT_BYPASS_LIMIT: usize = MAX_ESTATE_MANAGERS + 1;

/// The owner-only gate's alert (`EstateManagementModule.cs` 1208, the loop
/// recheck's at 931): the estate manager who is not the owner or an
/// administrator is told the method failed. `pub(crate)` because Q720's
/// experience door hands it to the frame, which raises it at consumption and
/// holds no copy of its own.
pub(crate) const PERMISSIONS_ALERT: &str = "Method EstateAccess Failed, you don't have permissions";

/// The full-list alert (`EstateManagementModule.cs` 1219): sent at most once
/// per request, which for one manager add is the only add there is.
const MANAGERS_FULL_ALERT: &str = "Estate Managers list is full";

/// The manager bits of the estate access type: add (1212) and remove
/// (1244). The allow bits (4 and 8) belong to Q619 and the group bits (16 and
/// 32) to Q620, both routed below; a request carrying a bit none of the three
/// rows claims still drops here.
const MANAGER_ADD: i32 = 256;
const MANAGER_REMOVE: i32 = 512;

/// The allow bits of the estate access type (Q619): add (960) and remove
/// (995), the two branches the pin's worker runs first of the six, and the
/// only two of them whose whole body the frame runs — neither reads a
/// permission, so unlike the ban add (1068) the gate answers nothing for
/// them and the cap, `AddEstateUser`'s skips, the ban row the add takes away
/// and `RemoveEstateUser` all belong to the frame's live estate model.
const ALLOW_ADD: i32 = 4;
const ALLOW_REMOVE: i32 = 8;

/// The group bits of the estate access type (Q620): add (1015) and remove
/// (1047), the two branches the pin's worker runs third of the six — after
/// the allow pair and before the ban pair. Like the allow branches neither
/// reads a permission of the target's, so the gate answers nothing for them
/// beyond the actor's own standing, and the cap, `AddEstateGroup`'s two skips
/// and `RemoveEstateGroup` belong to the frame's live estate model. What they
/// do not share with the allow branches is the reply: 1043 and 1063 write
/// `sendGroups` unconditionally inside the not-full `else` and the remove's
/// body, so [`NO_REPLY`] gates nothing on this path and the payload carries no
/// `need_reply` field at all.
const GROUP_ADD: i32 = 16;
const GROUP_REMOVE: i32 = 32;

/// The ban bits of the estate access type (Q618): add (1067) and remove
/// (1159), and the no-reply bit the flush honours on the allow and ban paths
/// (919, `needReply`). The group bits route too (Q620), but their branch
/// writes its reply whatever the bit holds, so on that path 1024 changes
/// nothing.
const BAN_ADD: i32 = 64;
const BAN_REMOVE: i32 = 128;
const NO_REPLY: i32 = 1024;

/// The two fan-out bits of the estate access type (Q719): apply the change to
/// this region's estate (1) and to the owner's others (2), the `doOtherEstates`
/// test at 920. They route nothing alone — a request carrying only them still
/// drops at the routed-bits test below, as the pin runs no branch on them —
/// but beside a routed bit they ride the delta's verdict to the frame, which
/// hands the fan-out facts to the region's worker ([`crate::estate_fanout`]).
const FAN_OUT_BITS: i32 = 1 | 2;

/// The experience bits of the estate access type (Q720): the key pair — the
/// pin's comment at 1407 says "add key experience" and the viewer's layout
/// calls the list trusted (`LLClientView.cs` 6577) — the allowed pair and the
/// blocked pair, each branch of `execExpDeltaRequests` (1407, 1440, 1460,
/// 1493, 1516, 1549).
///
/// They are **the same six numbers** as the access worker's allow (4 and 8),
/// group (16 and 32) and ban (64 and 128) bits above and mean something else,
/// because the two workers read the one `estateAccessType` integer against
/// their own branches: `LLClientView.cs` 11147 and 11156 are two different
/// method names over two different handlers, and a packet's bit is whatever
/// the handler the method name selects reads it to be. A bit's meaning is
/// therefore the worker's and not the integer's, which is why these six carry
/// their own names beside the three pairs above rather than reusing them.
/// Like those six, none reads a permission of the target's — the target is an
/// experience and not a person — so the gate answers nothing for them beyond
/// the actor's own standing, and the three caps, the three add methods' zero
/// and duplicate skips and the three removes' silent miss all belong to the
/// frame's live estate model.
const EXPERIENCE_KEY_ADD: i32 = 4;
const EXPERIENCE_KEY_REMOVE: i32 = 8;
const EXPERIENCE_ALLOWED_ADD: i32 = 16;
const EXPERIENCE_ALLOWED_REMOVE: i32 = 32;
const EXPERIENCE_BLOCKED_ADD: i32 = 64;
const EXPERIENCE_BLOCKED_REMOVE: i32 = 128;

/// The six bits the experience delta routes (Q720). The two fan-out bits and
/// the 1024 no-reply bit route nothing alone, as they do not on the access
/// path: a request carrying only those still drops at the routed-bits test
/// below, because the pin runs no branch on them either.
const EXPERIENCE_BITS: i32 = EXPERIENCE_KEY_ADD
    | EXPERIENCE_KEY_REMOVE
    | EXPERIENCE_ALLOWED_ADD
    | EXPERIENCE_ALLOWED_REMOVE
    | EXPERIENCE_BLOCKED_ADD
    | EXPERIENCE_BLOCKED_REMOVE;

/// The estate identities every gate and the admission bypass read: the
/// estate owner (`EstateSettings.m_EstateOwner`, `EstateSettings.cs` 228)
/// and the manager list (`l_EstateManagers`, 251). Shared across every
/// [`StaffGate`] clone, as the level cache is, so an estate manager delta
/// (Q617) is visible to the clones admission, the caps gate and the dispatch
/// closure hold; the pin needs no sharing because every read goes through
/// the one live `EstateSettings` object.
#[derive(Clone, Debug, Default)]
struct EstateIdentities {
    owner: Uuid,
    managers: Vec<Uuid>,
}

pub(crate) struct AccountLevel {
    pub level: i32,
    pub local_to_grid: bool,
}

/// Remembered account levels. A full cache still uses the level just read;
/// it only stops storing another id.
const LEVEL_CACHE: usize = ROOT_BYPASS_LIMIT + 40;

/// UserAccountCache schedules its UUID purge every five minutes while it holds accounts.
/// Advance those sweeps on access so an idle region needs no timer.
const LEVEL_SWEEP_SECS: u64 = 300;

#[derive(Default)]
struct LevelCache {
    entries: HashMap<Uuid, (i32, Instant)>,
    last_sweep: Option<Instant>,
}

impl LevelCache {
    fn purge(&mut self, now: Instant) {
        let Some(last) = self.last_sweep else { return };
        let ticks = now.duration_since(last).as_secs() / LEVEL_SWEEP_SECS;
        if ticks != 0 {
            let sweep = last + Duration::from_secs(ticks * LEVEL_SWEEP_SECS);
            self.entries.retain(|_, (_, expires)| *expires > sweep);
            self.last_sweep = (!self.entries.is_empty()).then_some(sweep);
        }
    }
}

/// Estate staff and grid-god flags used by admission.
#[derive(Clone)]
pub struct StaffGate {
    identities: Arc<Mutex<EstateIdentities>>,
    permissions: StaffPermissions,
    allow_grid_gods: bool,
    region_owner_is_god: bool,
    region_manager_is_god: bool,
    automatic_gods: bool,
    implicit_gods: bool,
    account_uri: String,
    scope_id: Uuid,
    levels: Arc<Mutex<LevelCache>>,
}

/// The three flags after `force_grid_gods_only`, in the order
/// `allow_grid_gods`, `region_owner_is_god`, `region_manager_is_god`.
pub fn fold_god_flags(allow: bool, owner: bool, manager: bool, force: bool) -> (bool, bool, bool) {
    if force {
        (true, false, false)
    } else {
        (allow, owner, manager)
    }
}

impl StaffGate {
    pub fn from_config(config: &RegionConfig) -> Self {
        Self {
            identities: Arc::new(Mutex::new(EstateIdentities {
                owner: config.estate_owner,
                managers: Vec::new(),
            })),
            permissions: config.staff_permissions,
            allow_grid_gods: config.allow_grid_gods,
            region_owner_is_god: config.region_owner_is_god,
            region_manager_is_god: config.region_manager_is_god,
            automatic_gods: config.automatic_gods,
            implicit_gods: config.implicit_gods,
            account_uri: config.user_account_server_uri.clone(),
            scope_id: config.scope_id,
            levels: Arc::new(Mutex::new(LevelCache::default())),
        }
    }

    pub fn apply_store(&mut self, access: ferroan_scene::EstateAccess) {
        let mut identities = self.lock_identities();
        if let Some(owner) = access.owner {
            identities.owner = owner;
        }
        identities.managers = access.managers;
    }

    pub fn set_managers(&mut self, managers: Vec<Uuid>) {
        let mut identities = self.lock_identities();
        identities.managers = managers
            .into_iter()
            .filter(|id| !id.is_nil())
            .take(MAX_ESTATE_MANAGERS)
            .collect();
    }

    fn lock_identities(&self) -> std::sync::MutexGuard<'_, EstateIdentities> {
        self.identities
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    /// The estate owner (`EstateSettings.EstateOwner`), the value the owner
    /// drop (816–817) and the owner-only gate (1206–1210) compare with.
    pub fn estate_owner(&self) -> Uuid {
        self.lock_identities().owner
    }

    /// The manager list (`EstateSettings.EstateManagers`), a snapshot.
    pub fn managers(&self) -> Vec<Uuid> {
        self.lock_identities().managers.clone()
    }

    /// The owner and the manager list in one snapshot, for the reads that
    /// need both without two locks.
    fn staff_snapshot(&self) -> (Uuid, Vec<Uuid>) {
        let identities = self.lock_identities();
        (identities.owner, identities.managers.clone())
    }

    pub fn set_allow_grid_gods(&mut self, allow: bool) {
        self.allow_grid_gods = allow;
    }

    /// Remember a local account level.
    pub fn note_level(&self, agent: Uuid, level: i32) {
        self.note_account(
            agent,
            AccountLevel {
                level,
                local_to_grid: true,
            },
        );
    }

    pub(crate) fn note_account(&self, agent: Uuid, account: AccountLevel) {
        let mut levels = self
            .levels
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let now = Instant::now();
        levels.purge(now);
        if levels.entries.len() >= LEVEL_CACHE && !levels.entries.contains_key(&agent) {
            return;
        }
        levels.last_sweep.get_or_insert(now);
        let ttl = Duration::from_secs(if account.local_to_grid { 3600 } else { 172800 });
        levels.entries.insert(agent, (account.level, now + ttl));
    }

    pub fn account_uri(&self) -> &str {
        &self.account_uri
    }

    pub fn scope_id(&self) -> Uuid {
        self.scope_id
    }

    /// A level is needed only for someone who is not already estate staff.
    pub fn needs_account_level(&self, agent: Uuid) -> bool {
        self.permissions == StaffPermissions::Enforce
            && self.allow_grid_gods
            && !agent.is_nil()
            && !self.is_estate_staff(agent)
    }

    pub fn cached_level(&self, agent: Uuid) -> Option<i32> {
        let mut cache = self
            .levels
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        cache.purge(Instant::now());
        cache.entries.get(&agent).map(|(level, _)| *level)
    }

    /// `PermissionsModule.IsAdministrator` (`PermissionsModule.cs` 617–631).
    /// Nil is never an administrator. A grid god uses the cached account
    /// level and does not open an account lookup from this call. Without the
    /// permissions module the handler's rules do not exist and this reports
    /// no administrator; admission models the handler-less
    /// `Scene.Permissions` default through [`Self::bypasses`] instead.
    pub fn is_administrator(&self, agent: Uuid) -> bool {
        if agent.is_nil() {
            return false;
        }
        self.is_god(agent, None)
    }

    /// [`Self::is_administrator`] with the grid level handed in rather than
    /// looked up (Q912 FIX 7).
    ///
    /// The difference is the whole of it, and it is a cache. [`Self::is_god`]
    /// resolves the level as `level.or_else(|| self.cached_level(agent))`, so
    /// [`Self::is_administrator`] with no level in hand reads the
    /// one-hour local entry `note_account` writes — and that write is refused
    /// outright once the cache is full and the agent is not already in it
    /// (351-356), so a grid god can be absent from it without ever having been
    /// present. Both are roads to the same wrong answer: an administrator the
    /// pin admits and this refuses.
    ///
    /// The pin does not take either road when the agent is in front of it.
    /// `PermissionsModule.IsGridAdministrator` (640-660) reads the presence
    /// first — `ScenePresence sp = m_scene.GetScenePresence(user); if (sp is
    /// not null) return (sp.GodController.UserLevel >= 200);` at 650-652 — and
    /// only falls through to the account service's `GetUserAccount` at
    /// 654-656 when there is no presence. `ScenePresence` builds its
    /// `GodController` with the fetched account level (`GodController.cs` 62-66),
    /// so the level the pin compares is the one carried on the presence and it
    /// cannot expire underneath the comparison.
    ///
    /// So a caller that has the presence passes its
    /// [`ferroan_scene::GodController::user_level`] here as `Some`, and the
    /// cache is never consulted; a caller that does not have one passes `None`
    /// and gets [`Self::is_administrator`]. [`Self::is_god`] already does the
    /// whole of `IsAdministrator` (617-631) around that level, so nothing else
    /// changes: nil is still never an administrator, the two estate flags still
    /// answer before the grid clause, and `allow_grid_gods` still gates it.
    pub fn is_administrator_with_level(&self, agent: Uuid, level: Option<i32>) -> bool {
        if agent.is_nil() {
            return false;
        }
        self.is_god(agent, level)
    }

    /// `Scene.Permissions.IsAdministrator`, the read the set-home chain asks
    /// first (`LandManagementModule.cs` 2666, Q658b). It is not
    /// [`Self::is_administrator`]: that one is the permissions module's own
    /// handler (`PermissionsModule.cs` 617-631), which exists only under a
    /// module, whereas this is the event the handler is subscribed to
    /// (`PermissionsModule.cs` 257). With no module registered the event has
    /// no handler and the event answers **true** for every agent
    /// (`Scene.Permissions.cs` 911-923), so a region with no permissions
    /// module admits everyone here — the opposite of
    /// [`Self::is_administrator`], and the same inversion
    /// [`Self::bypasses`] and [`Self::can_issue_estate_command`] already carry.
    ///
    /// The set-home chain asks `IsAdministrator` and then `IsGod` (2666-2667),
    /// which are byte-identical at this pin and raise the same event
    /// (`Scene.Permissions.cs` 883-895 and 911-923), so one call answers both
    /// arms and the second cannot disagree with the first.
    ///
    /// `StaffPermissions::Bypass` is the module loaded with
    /// `serverside_object_permissions` off (`StaffPermissions::read` in
    /// `config.rs`): the handler exists and runs, so this asks it. The event
    /// has no bypass rung of its own, unlike `CanIssueEstateCommand`, which
    /// checks the bypass value first.
    pub fn is_scene_administrator(&self, agent: Uuid) -> bool {
        match self.permissions {
            StaffPermissions::NoModule => true,
            StaffPermissions::Bypass | StaffPermissions::Enforce => self.is_administrator(agent),
        }
    }

    /// `IsGod` or `IsEstateManager`. Either one skips the root-agent count.
    pub fn bypasses(&self, agent: Uuid, level: Option<i32>) -> bool {
        if self.permissions == StaffPermissions::NoModule {
            // ScenePermissions.IsGod has no registered handler.
            return true;
        }
        if agent.is_nil() {
            return false;
        }
        self.permissions == StaffPermissions::Bypass
            || self.is_god(agent, level)
            || self.is_estate_staff(agent)
    }

    /// `Scene.Permissions.CanIssueEstateCommand` (`Scene.Permissions.cs`
    /// 867-880) with the permissions module's handler behind it
    /// (`PermissionsModule.cs` 1548-1560). The region-info write paths and
    /// the (260) packet gates ask with `ownerCommand` false
    /// (`DispatchRegionInfo.cs` 30, `LLClientView.cs` 11031 and its sibling
    /// cases), so the chain is the bypass value, then `IsAdministrator`
    /// (617-631), then `IsEstateManager` (674-679) — each rejecting the nil
    /// UUID first. With no module the event has no handler and every caller
    /// is allowed; the module's bypass returns its value, which defaults to
    /// true (82) and only the console changes (483), unmodeled here as
    /// everywhere else. The one caller that asks with the owner flag is
    /// [`Self::can_issue_owner_estate_command`].
    pub fn can_issue_estate_command(&self, agent: Uuid) -> bool {
        match self.permissions {
            StaffPermissions::NoModule => true,
            StaffPermissions::Bypass => true,
            StaffPermissions::Enforce => {
                !agent.is_nil() && (self.is_administrator(agent) || self.is_estate_staff(agent))
            }
        }
    }

    /// One `estateaccessdelta` delta (Q617's manager bits, Q618's ban bits,
    /// Q619's allow bits), in the pin's order: the outer gate, the owner
    /// drop, the allow branch's routing, the ban branch's, the owner-only
    /// gate, the manager add and the manager remove. The answer is what the
    /// frame side sends — the allow and ban instructions, the alert and the
    /// `setaccess` reply — and the committed list, which the caller carries
    /// to the frame's mirror and which every later read of this gate sees:
    /// the identities are shared across the clones (Q617's reason for the
    /// `Arc<Mutex>`).
    ///
    /// The pin's loop recheck (927–933) asks the same question of the same
    /// module handlers as the outer gate (`LLClientView.cs` 11149): in
    /// enforcement it is the gate's own condition, and with no module
    /// registered the events have no subscriber and answer true for
    /// everyone, so the recheck cannot fail where either door is reachable.
    /// Bypass answers the recheck for every actor but nil —
    /// `IsGridAdministrator` returns the bypass value (641–643) while both
    /// nil checks (617–619, 674–676) come first — the unreachable-input
    /// divergence docs/found/Q617.md records, where Ferroan's bypass
    /// answers true at both of its gates and commits. The allow bits carry
    /// the same divergence on two recorded rows (Q619, docs/found/Q619.md)
    /// beside the manager bits' one. The outer gate's
    /// silent drop stands in for both doors, and its alert text is the
    /// owner-only gate's (1208, the same string the recheck sends at 931).
    ///
    /// A request carrying none of the eight bits this gate routes — the two
    /// fan-out bits (1 and 2, Q719's) alone, the 1024 no-reply bit, or nothing
    /// at all — drops here as before: the pin runs no branch on those either,
    /// so both sides answer with nothing and there is no divergence to record.
    /// Beside a routed bit the fan-out bits do their work (Q719): 920's
    /// `doOtherEstates` test rides the delta to the frame, and the gate
    /// attaches the fan-out facts below — who the agent is, whom the delta
    /// names, the administrator read the pin takes of the agent at 927, and
    /// which manager loops ran. The group bits (16 and 32) left this paragraph
    /// when Q620 routed them, with the ban bits (64 and 128) when Q618 did and
    /// the allow bits (4 and 8) when Q619 did.
    pub fn estate_access_delta(
        &self,
        agent: Uuid,
        invoice: Uuid,
        access_type: i16,
        user: Uuid,
    ) -> EstateDeltaSend {
        // The one path the region's dispatch closure runs, with an identity
        // callback: the gates, the commit and the callback all happen inside a
        // single acquisition of the identities lock. There is no second
        // implementation for a caller to pick by accident.
        self.estate_access_delta_posted(agent, invoice, access_type, user, |send| send)
    }

    /// [`Self::estate_access_delta`] as **one ordered step**: `post` is called
    /// with the snapshot while the identities lock is still held, so the commit
    /// and the caller's hand-off of it cannot be separated by another circuit.
    ///
    /// The parcel map's estate row mirror is installed by the frame thread from
    /// the snapshot this hands over, and the pin needs no mirror because every
    /// read goes through its one live `EstateSettings`. Each login is served by
    /// its own task and the region spawns one per accepted agent, so two circuits
    /// reach this method at once; with the commit and the hand-off as two steps
    /// they can commit in one order and reach the frame queue in the other,
    /// leaving the mirror holding a list older than this gate's permanently until
    /// the next delta, and so refusing at `IsEstateManagerOrOwner` a manager the
    /// gate has just admitted. Holding the lock across the post makes the queue
    /// order the commit order.
    ///
    /// The post cannot lengthen the acquisition for long and cannot deadlock: the
    /// frame's request channel is unbounded (`std::sync::mpsc::channel`, so
    /// `Sender::send` never blocks and only fails once the frame is gone, which
    /// is the stopped-frame arm the caller warns on), and the frame thread lives
    /// in another crate and never takes this lock.
    pub fn estate_access_delta_posted<F, R>(
        &self,
        agent: Uuid,
        invoice: Uuid,
        access_type: i16,
        user: Uuid,
        post: F,
    ) -> R
    where
        F: FnOnce(EstateDeltaSend) -> R,
    {
        // The outer gate (11149): a failure is the pin's silent return. Read
        // before the lock because `can_issue_estate_command` takes the
        // identities itself, and a `std` mutex is not reentrant.
        if !self.can_issue_estate_command(agent) {
            return post(EstateDeltaSend::default());
        }
        let bits = i32::from(access_type);
        if bits
            & (MANAGER_ADD
                | MANAGER_REMOVE
                | BAN_ADD
                | BAN_REMOVE
                | ALLOW_ADD
                | ALLOW_REMOVE
                | GROUP_ADD
                | GROUP_REMOVE)
            == 0
        {
            return post(EstateDeltaSend::default());
        }
        let mut identities = self.lock_identities();
        // The owner drop (816–817): the request never queues, whatever the
        // bits and the actor are — the estate owner is not a manager, and
        // the pin refuses to process a delta naming it.
        if user == identities.owner {
            return post(EstateDeltaSend::default());
        }
        // The allow branches (960–993 add, 995–1013 remove, Q619) route first
        // of the four the gate carries, in the pin's own order: the worker
        // runs 960 before 1015, 1015 before 1067 and 1067 before the manager
        // bits at 1212. One delta can carry the allow-add and ban-add bits
        // together (4 | 64), where the two branches undo each other: the allow
        // add puts the target on the list and takes its ban rows away (986,
        // 987), and the ban add then takes the entry the allow add has just
        // made (1133, 1134), so the access list the flush writes holds no
        // target. The gate answers nothing here — neither allow branch reads a
        // permission, so there is no target read for it and no alert of its
        // own — and the payload is the branch's shape and nothing more: the
        // echoed invoice, the target, the two flags and `needReply` (919),
        // which the frame turns into the cap alert, `AddEstateUser`'s two
        // skips, the ban rows the add takes away and the queued reply.
        let mut access = None;
        if bits & (ALLOW_ADD | ALLOW_REMOVE) != 0 {
            access = Some(EstateAccessListDelta {
                invoice,
                target: user,
                add: bits & ALLOW_ADD != 0,
                remove: bits & ALLOW_REMOVE != 0,
                need_reply: bits & NO_REPLY == 0,
            });
        }
        // The group branches (1015–1045 add, 1047–1064 remove, Q620) route
        // third, between the allow pair above and the ban pair below, which is
        // the pin's worker's own order. The gate answers nothing here either —
        // neither branch reads a permission of the target's — and the payload
        // is the branch's shape and nothing more: the echoed invoice, the
        // target and the two flags. There is no `needReply` among them because
        // the branch has no use for one: 1043 writes `sendGroups` inside the
        // cap's `else` and 1063 writes it unconditionally, so the code-2 reply
        // goes out on every add that was not refused and on every remove, with
        // bit 1024 set or clear. The frame turns the payload into the cap
        // alert, `AddEstateGroup`'s zero and duplicate skips,
        // `RemoveEstateGroup`'s silent miss and the queued list.
        let mut groups = None;
        if bits & (GROUP_ADD | GROUP_REMOVE) != 0 {
            groups = Some(EstateGroupsDelta {
                invoice,
                target: user,
                add: bits & GROUP_ADD != 0,
                remove: bits & GROUP_REMOVE != 0,
            });
        }
        // The ban branch (1067–1199, Q618) routes before the owner-only
        // gate, after the allow and group branches above: the pin's worker
        // runs it third of the four this gate carries, and the comment at
        // 1202–1205 says a request without the manager bits gets no
        // owner-only refusal, "so an estate manager who changes access,
        // groups or bans is not told it failed". The gate answers the one
        // read only the permissions side holds — `IsAdministrator(target)`
        // at 1068 — and the frame runs the rest against the live estate
        // model: the cap, the duplicate, `AddBan`'s own fold, the allow
        // entry, the lists and the send-home leg. A refusal the frame finds
        // (the administrator alert the gate's answer raises, the full list,
        // the duplicate) suppresses the add's reply the way the pin's
        // branch structure does (1155–1156), and the remove branch queues
        // its own whenever it runs (1198–1199).
        let mut bans = None;
        if bits & (BAN_ADD | BAN_REMOVE) != 0 {
            bans = Some(EstateBansDelta {
                invoice,
                target: user,
                add: bits & BAN_ADD != 0,
                remove: bits & BAN_REMOVE != 0,
                // The pin asks only on the add path (1068); the remove
                // branch has no administrator read, so a remove-only delta
                // never consults the level cache for this.
                target_is_admin: bits & BAN_ADD != 0
                    && self.ban_target_is_administrator(user, &identities),
                need_reply: bits & NO_REPLY == 0,
            });
        }
        // The fan-out facts (Q719, 920): either do-other-estates bit set, the
        // delta carries who walks the owner's other estates. The requester
        // read is the pin's own at 927 — `IsAdministrator(agentID)`, the same
        // fold as the ban target's at 1068 through the same world branches
        // ([`Self::ban_target_is_administrator`]) — and it short-circuits
        // every per-estate eligibility filter the walk runs (951–952). The
        // two manager flags start false and the arms below set them when
        // their loop ran; the owner-only gate's refusal send carries these
        // facts with both flags false, the shape the pin's `continue` at 1209
        // leaves: the allow, group and ban loops before it already ran and
        // marked `changed` (982, 1004, 1036, 1056, 1119, 1186).
        let mut fan_out = (bits & FAN_OUT_BITS != 0).then(|| EstateFanOut {
            agent,
            target: user,
            is_admin: self.ban_target_is_administrator(agent, &identities),
            manager_add: false,
            manager_remove: false,
        });
        // The owner-only gate (1206–1210): an administrator or the estate
        // owner; an estate manager who is not the owner is told it failed.
        // Only the manager bits reach it — the allow, group and ban branches
        // above already ran, and the pin's `continue` there leaves all three
        // replies queued for the flush (877–884, 990–991, 1043, 1063,
        // 1198–1199), which this struct still carries.
        if bits & (MANAGER_ADD | MANAGER_REMOVE) != 0 && !self.owner_gate(agent, &identities) {
            return post(EstateDeltaSend {
                alert: Some(PERMISSIONS_ALERT.to_owned()),
                access,
                groups,
                bans,
                managers: None,
                fan_out,
            });
        }
        let mut alert = None;
        let mut changed = None;
        // Manager add (1212–1242): the full list alerts once and commits
        // nothing; otherwise `AddEstateManager` (`EstateSettings.cs`
        // 362–369) runs — which ignores a zero id and a duplicate — and the
        // reply is queued either way, the list unchanged for the two.
        if bits & MANAGER_ADD != 0 {
            if identities.managers.len() >= MAX_ESTATE_MANAGERS {
                alert = Some(MANAGERS_FULL_ALERT.to_owned());
            } else {
                // The fan-out's manager add ran (Q719): the pin's loop at
                // 1224–1235 sits inside this same `else`, and the flag is set
                // here rather than derived after both arms, because the
                // remove below pops the list this arm's cap just read.
                if let Some(facts) = fan_out.as_mut() {
                    facts.manager_add = true;
                }
                if !user.is_nil() && !identities.managers.contains(&user) {
                    identities.managers.push(user);
                }
                changed = Some(identities.managers.clone());
            }
        }
        // Manager remove (1244–1262): no cap and no already-there alert.
        // `List.Remove` takes the first occurrence (`EstateSettings.cs`
        // 371–374), and the add's duplicate rule keeps at most one.
        if bits & MANAGER_REMOVE != 0 {
            // The fan-out's manager remove ran (Q719): the pin's loop at
            // 1246–1256 has nothing in front of it but the arm's own bit, so
            // the flag rides the arm whenever it is reached.
            if let Some(facts) = fan_out.as_mut() {
                facts.manager_remove = true;
            }
            if let Some(position) = identities.managers.iter().position(|id| *id == user) {
                identities.managers.remove(position);
            }
            changed = Some(identities.managers.clone());
        }
        let send = EstateDeltaSend {
            alert,
            access,
            groups,
            bans,
            managers: changed.map(|managers| EstateManagersReply { invoice, managers }),
            fan_out,
        };
        // Inside the acquisition, with the guard still held.
        post(send)
    }

    /// One `estateexperiencedelta` delta (Q720), in the pin's order: the outer
    /// gate, the routed-bits test, the loop recheck and the fan-out facts. The
    /// answer is what the frame side sends — the three lists' branch
    /// instructions and, on a recheck failure, the pin's alert — and it
    /// commits nothing here.
    ///
    /// This is a second method and not a fourth payload on
    /// [`Self::estate_access_delta`] because the pin runs the two on **two
    /// workers** — `execAccessDeltaRequests` and `execExpDeltaRequests` (861
    /// and 1312) — over two different UDP method names (`LLClientView.cs`
    /// 11147 and 11156), and the six bits mean different things to the two.
    /// Three differences follow from the second worker and are the reason this
    /// is not a flag on the first:
    ///
    /// - **No owner drop.** `handleEstateExperienceDeltaRequest` (1281–1299)
    ///   has no counterpart of `HandleEstateAccessDeltaRequest`'s return at
    ///   816–817, so the estate owner is a manager of its own estate like any
    ///   other and a delta naming it commits.
    /// - **No owner-only gate and no manager arms.** This worker has no
    ///   `sendManagers` dictionary (1319 holds the reply's and nothing else)
    ///   and no bits 256 and 512, so the gate commits no list here and takes
    ///   no identities lock across the answer: the access delta holds that
    ///   lock because it commits the manager list inside it and the parcel
    ///   mirror reads the commit, and there is no such order to fix.
    /// - **The recheck is answered, not stood in for.** The two rechecks are
    ///   byte-identical — 1376–1382 is 927–933 down to the comment's typo at
    ///   1377 — and [`Self::estate_access_delta`] lets the outer gate's silent
    ///   drop stand in for both of its doors. This one sends the pin's alert,
    ///   because the row asks for the refusal to be witnessed and the alert is
    ///   the only observable the recheck has.
    ///
    /// A request carrying none of the six bits routes — the two fan-out bits
    /// (1 and 2) alone, the 1024 no-reply bit, or nothing at all — drops here
    /// as the pin drops it, running no branch on any of them.
    pub fn estate_experience_delta(
        &self,
        agent: Uuid,
        invoice: Uuid,
        access_type: i16,
        experience: Uuid,
    ) -> EstateExperienceDeltaSend {
        // The outer gate (`LLClientView.cs` 11157, the same call 11148 makes
        // for the access delta): a failure is the pin's silent return, with no
        // alert and nothing queued. Read before the lock because
        // `can_issue_estate_command` takes the identities itself, and a `std`
        // mutex is not reentrant.
        if !self.can_issue_estate_command(agent) {
            return EstateExperienceDeltaSend::default();
        }
        let bits = i32::from(access_type);
        if bits & EXPERIENCE_BITS == 0 {
            return EstateExperienceDeltaSend::default();
        }
        let identities = self.lock_identities();
        // The loop recheck (1376–1382): `IsAdministrator` then
        // `IsEstateManager`, and a failure is the pin's alert plus `continue`
        // — the request is dropped, the three lists unchanged and no reply
        // queued. In enforcement the outer gate's own condition already
        // implies it, and with no module registered both events have no
        // handler and answer true for everyone, so the recheck cannot fail
        // where either door is reachable. In the bypass world it fails for the
        // nil actor alone — `IsGridAdministrator` returns the bypass value
        // (640–643) for every other actor while both nil checks (617–619,
        // 674–676) come first. Unlike the access worker above, which answers
        // the recheck with the outer gate's silent drop and so commits, this
        // worker raises the alert the pin raises at 931 and routes nothing:
        // the recorded `experience bypass nil-actor-adds-key` row and this
        // return agree, and Q617's divergence stays on the access side.
        let is_admin = self.ban_target_is_administrator(agent, &identities);
        if !is_admin && !self.is_scene_estate_manager(agent, &identities) {
            return EstateExperienceDeltaSend {
                alert: Some(PERMISSIONS_ALERT.to_owned()),
                ..Default::default()
            };
        }
        // The fan-out facts (1369, 1384–1405): either do-other-estates bit set,
        // and the delta carries who walks the owner's other estates. The
        // requester read is the pin's own at 1376 — the `isadmin` the recheck
        // took and the per-estate filter at 1400 short-circuits — and the two
        // manager flags stay false because this worker has no manager arms to
        // set them, which the fan-out's experience walk reads as no manager
        // flag to consult. `target` is the **experience** here and not a user
        // (`EstateManagementModule.cs` 1364), the id every branch adds or
        // removes.
        let fan_out = (bits & FAN_OUT_BITS != 0).then_some(EstateFanOut {
            agent,
            target: experience,
            is_admin,
            manager_add: false,
            manager_remove: false,
        });
        // `needReply` (1368): bit 1024 clear. Unlike the access worker's group
        // branches, all six of these gate their reply write on it (1435, 1456,
        // 1488, 1509, 1544, 1565), so the payload carries the field.
        let need_reply = bits & NO_REPLY == 0;
        let mut send = EstateExperienceDeltaSend::default();
        // The three branches in the pin's worker's own order — the key pair at
        // 1407 and 1440, the allowed pair at 1460 and 1493, the blocked pair
        // at 1516 and 1549 — each one payload carrying both of its list's
        // bits, since one request can carry any of the six. The gate answers
        // nothing else for them: the three caps, the three add methods' zero
        // and duplicate skips (`EstateSettings.cs` 482–489, 502–509,
        // 522–530) and the three removes' silent miss (491–495, 511–515,
        // 532–536) all belong to the frame's live estate model.
        if bits & (EXPERIENCE_KEY_ADD | EXPERIENCE_KEY_REMOVE) != 0 {
            send.key = Some(EstateExperienceListDelta {
                invoice,
                target: experience,
                add: bits & EXPERIENCE_KEY_ADD != 0,
                remove: bits & EXPERIENCE_KEY_REMOVE != 0,
                need_reply,
            });
        }
        if bits & (EXPERIENCE_ALLOWED_ADD | EXPERIENCE_ALLOWED_REMOVE) != 0 {
            send.allowed = Some(EstateExperienceListDelta {
                invoice,
                target: experience,
                add: bits & EXPERIENCE_ALLOWED_ADD != 0,
                remove: bits & EXPERIENCE_ALLOWED_REMOVE != 0,
                need_reply,
            });
        }
        if bits & (EXPERIENCE_BLOCKED_ADD | EXPERIENCE_BLOCKED_REMOVE) != 0 {
            send.blocked = Some(EstateExperienceListDelta {
                invoice,
                target: experience,
                add: bits & EXPERIENCE_BLOCKED_ADD != 0,
                remove: bits & EXPERIENCE_BLOCKED_REMOVE != 0,
                need_reply,
            });
        }
        send.fan_out = fan_out;
        send
    }

    /// The loop recheck asked a second time, at **consumption** and not only at
    /// ingress (Q720): `IsAdministrator(agentID)` then `IsEstateManager(agentID)`,
    /// 1376–1382 for the experience worker and byte-identical to 927–933 for the
    /// access one. [`Self::estate_experience_delta`] asks it once, where the
    /// packet is answered, and the region's experience door asks it again when
    /// the frame consumes the queued request — a request that waited behind frame
    /// work long enough can meet a manager the estate has since removed, and the
    /// pin asks at dequeue for exactly that reason.
    ///
    /// `false` is the requester who lost the rights, and the caller turns it into
    /// the pin's alert at 1380, [`PERMISSIONS_ALERT`]: the sentence is this
    /// crate's constant and the frame holds no copy of it, which is why the door
    /// carries the text and not a flag.
    pub fn holds_estate_rights(&self, agent: Uuid) -> bool {
        let identities = self.lock_identities();
        self.ban_target_is_administrator(agent, &identities)
            || self.is_scene_estate_manager(agent, &identities)
    }

    /// The administrator half of [`Self::holds_estate_rights`], asked alone and
    /// at **consumption** (Q720).
    ///
    /// The pin reads `isadmin` once at its dequeue (1376) and then filters every
    /// estate its owner-wide walk reaches with that one value (1400), so a
    /// requester who is an administrator walks every estate the owner holds and
    /// one who is not walks only the ones they manage or own. The recheck folds
    /// the two halves into one Boolean and cannot answer the walk's filter: it
    /// says *may act at all*, and the filter needs *as an administrator*. A
    /// requester who lost the administrator flag inside the idle interval but
    /// still manages this estate passes the recheck and must not pass the filter
    /// as an administrator, or it edits other estates of the owner's it does not
    /// manage.
    ///
    /// It is **not** [`Self::is_scene_administrator`], although both answer
    /// `IsAdministrator`. This is the same predicate [`Self::estate_experience_delta`]
    /// asked at ingress to build the fan-out facts and [`Self::holds_estate_rights`]
    /// folds, so the two reads differ only in when they were asked and not in
    /// what they ask; `is_scene_administrator` runs the permissions module's own
    /// handler under `StaffPermissions::Bypass`, whereas this returns the bypass
    /// value before any other rule (`PermissionsModule.cs` 640–643, recorded at
    /// [`Self::ban_target_is_administrator`]). A filter that switched predicate at
    /// consumption would narrow the walk against the ingress read it is meant to
    /// refresh, in the one world where the two disagree.
    pub fn holds_administrator_rights(&self, agent: Uuid) -> bool {
        let identities = self.lock_identities();
        self.ban_target_is_administrator(agent, &identities)
    }

    /// The ban branch's target read and the fan-out's requester read:
    /// `Scene.Permissions.IsAdministrator(user)` at 1068 and
    /// `IsAdministrator(agentID)` at 927 — the `isadmin` Q719's
    /// `doOtherEstates` facts carry — as each permissions world answers it
    /// (Q618).
    ///
    /// With no module registered the event has no handler and the
    /// handler-less default answers **true for everyone, nil included**
    /// (`Scene.Permissions.cs` 911–924: the invocation list is empty, the
    /// loop never runs, `return true` follows) — so in that world every
    /// ban add is refused with `Cannot ban a Administrator` (1071). In the
    /// bypass world the module's handler runs: the nil check comes first
    /// (`PermissionsModule.cs` 617–619, so a nil target is refused the add
    /// nowhere — it proceeds), and every other target reaches
    /// `IsGridAdministrator`, which returns the bypass value before any
    /// other rule (640–643) — true, as the field initializer (82) and the
    /// console-only setter (483) leave it. In enforcement the handler's own
    /// fold runs: [`Self::is_administrator_snapshot`], the nil rule, the two
    /// region-god keys and the grid-god level, which is the same chain the
    /// worker's recheck (927–933) and the owner-only gate take through
    /// [`Self::can_issue_estate_command`].
    ///
    /// Q719 asks the same question of the requesting agent as of a ban
    /// target — the pin puts the same module to the same id twice, at 927 and
    /// 1068 — so one function carries both reads and the name keeps the
    /// first, which docs/found/Q618.md and Q619.md cite it by.
    fn ban_target_is_administrator(&self, target: Uuid, identities: &EstateIdentities) -> bool {
        match self.permissions {
            StaffPermissions::NoModule => true,
            StaffPermissions::Bypass => !target.is_nil(),
            StaffPermissions::Enforce => self.is_administrator_snapshot(target, identities),
        }
    }

    /// `Scene.Permissions.IsEstateManager(agentID)`, the second read of the
    /// two estate deltas' loop rechecks — 927–933 for the access worker and
    /// 1376–1382 for the experience worker's, the two blocks byte-identical
    /// down to the comment's typo (`// just i case` at 928, `// just in case`
    /// at 1377). It is **not** [`Self::is_estate_staff`]: that one is
    /// `EstateSettings.IsEstateManagerOrOwner` (`EstateSettings.cs` 376–379),
    /// the estate's own list read, whereas this is the permissions event the
    /// recheck raises, and the two differ in one world.
    ///
    /// With no permissions module registered the event has no handler and
    /// answers **true for everyone, nil included** (`Scene.Permissions.cs`
    /// 911–923: the invocation list is empty, the loop never runs, `return
    /// true` follows) — the same handler-less default
    /// [`Self::ban_target_is_administrator`] records for `IsAdministrator`,
    /// and the reason the recheck cannot fail in that world. Under a module
    /// the handler runs, `PermissionsModule.IsEstateManager` (674–679): the
    /// nil UUID rejected first, then `IsEstateManagerOrOwner`. It carries no
    /// bypass rung of its own — unlike `IsGridAdministrator` (640–643), whose
    /// bypass value [`Self::ban_target_is_administrator`] returns for the
    /// first read — so the bypass world runs the handler's fold and the nil
    /// actor fails it, which is where the recheck's alert is reachable.
    /// The caller holds the identities lock.
    fn is_scene_estate_manager(&self, agent: Uuid, identities: &EstateIdentities) -> bool {
        match self.permissions {
            StaffPermissions::NoModule => true,
            StaffPermissions::Bypass | StaffPermissions::Enforce => {
                !agent.is_nil()
                    && (agent == identities.owner || identities.managers.contains(&agent))
            }
        }
    }

    /// `PermissionsModule.CanIssueEstateCommand` with `ownerCommand` true
    /// (1548–1560): the administrator, else the estate owner
    /// (`IsEstateOwner` 381–384, plain equality — no nil rule of its own;
    /// the administrator arm rejects nil first). An estate manager who is
    /// not the owner fails it. The caller holds the identities lock; the
    /// administrator fold runs against the held snapshot, with the level
    /// cache's own lock behind it (a leaf lock: no path takes levels before
    /// identities, so the nesting cannot cycle).
    fn owner_gate(&self, agent: Uuid, identities: &EstateIdentities) -> bool {
        match self.permissions {
            StaffPermissions::NoModule | StaffPermissions::Bypass => true,
            StaffPermissions::Enforce => {
                self.is_administrator_snapshot(agent, identities) || identities.owner == agent
            }
        }
    }

    /// `IsAdministrator` (617–631) against a held identities snapshot: the
    /// nil rule, then [`Self::is_god`]'s arms with the identities read from
    /// the snapshot instead of re-locking.
    fn is_administrator_snapshot(&self, agent: Uuid, identities: &EstateIdentities) -> bool {
        if agent.is_nil() {
            return false;
        }
        if self.permissions == StaffPermissions::NoModule {
            // These rules are the module handler's; with no module
            // registered the handler does not exist.
            return false;
        }
        if self.region_owner_is_god && agent == identities.owner {
            return true;
        }
        if self.region_manager_is_god
            && (agent == identities.owner || identities.managers.contains(&agent))
        {
            return true;
        }
        self.allow_grid_gods
            && self
                .cached_level(agent)
                .is_some_and(|value| value >= GOD_USER_LEVEL)
    }

    /// The same chain with `ownerCommand` true — `CanIssueEstateCommand`'s
    /// owner arm (`PermissionsModule.cs` 1556-1557): the bypass value, then
    /// `IsAdministrator` (617-631), then
    /// `RegionInfo.EstateSettings.IsEstateOwner` (`EstateSettings.cs`
    /// 381-384, `m_EstateOwner.Equals(avatarID)`) in place of
    /// `IsEstateManager`. Q739's bake is the path that asks with it
    /// (`TerrainModule.client_OnBakeTerrain` 1551, after the packet's own
    /// false-flag gate at `LLClientView.cs` 11236).
    ///
    /// The one difference below the administrator rule is nil:
    /// `IsEstateManager` rejects the nil UUID first (674-676), and
    /// `IsEstateOwner` carries no such guard, so the pin answers
    /// `EstateOwner.Equals(nil)` — true only for an estate whose owner is
    /// unset. Ferroan's owner is a real identity from the estate store or
    /// the config, and the circuit's agent id matched the packet before
    /// either gate runs, so the nil comparison is unreachable from the
    /// wire; it is ported as written rather than guarded, and the guard the
    /// manager arm carries above is the pin's own at 619-620 and 675-676.
    pub fn can_issue_owner_estate_command(&self, agent: Uuid) -> bool {
        match self.permissions {
            StaffPermissions::NoModule => true,
            StaffPermissions::Bypass => true,
            StaffPermissions::Enforce => {
                self.is_administrator(agent) || agent == self.estate_owner()
            }
        }
    }

    fn is_estate_staff(&self, agent: Uuid) -> bool {
        let (owner, managers) = self.staff_snapshot();
        agent == owner || managers.contains(&agent)
    }

    fn is_god(&self, agent: Uuid, level: Option<i32>) -> bool {
        if self.permissions == StaffPermissions::NoModule {
            // These rules are the module handler's (`PermissionsModule.cs`
            // 617–631); with no module registered the handler does not exist,
            // and the viewer-god path reads the same keys on its own
            // (`GodController.cs` 74–112) without these flags.
            return false;
        }
        let (owner, staff) = self.staff_snapshot();
        if self.region_owner_is_god && agent == owner {
            return true;
        }
        if self.region_manager_is_god && (agent == owner || staff.contains(&agent)) {
            return true;
        }
        let level = level.or_else(|| self.cached_level(agent));
        self.allow_grid_gods && level.is_some_and(|value| value >= GOD_USER_LEVEL)
    }

    /// Whether this agent needs an account level. Two readers need it, and
    /// both read the shared cache: the viewer-god flag, and the level the
    /// region installs as `GodController.UserLevel` for the freeze's gate
    /// (`LandManagementModule.cs` 2562), which is the account level alone and
    /// so has to be there on a region that allows no grid gods either. C#
    /// fetches the account for every presence, estate staff included
    /// (`ScenePresence.cs` 1208–1218), and `CalcRightsGodLevel` applies that
    /// level to every agent (`GodController.cs` 138): the estate identities
    /// fill only the implicit paths, so a grid god who is estate staff keeps
    /// the grid level and the viewer-god flag. The gate therefore admits every
    /// non-nil candidate, as Q386's fetch fix left it and as the pin's own
    /// unconditional construction does, and the shared cache keeps the lookup
    /// cheap. Unlike the admission lookup ([`Self::needs_account_level`]) this
    /// does not need the permissions module: `GodController` reads the config
    /// keys directly (`GodController.cs` 74–99).
    pub fn needs_god_level(&self, agent: Uuid) -> bool {
        !agent.is_nil()
    }

    /// `GodController.CalcRightsGodLevel` (`GodController.cs` 135–152). The
    /// folded `allow_grid_gods` already carries `force_grid_gods_only`, which
    /// forces the grid flag on and the estate flags off; that makes C#'s
    /// force early return equivalent to falling through with the estate flags
    /// off. The implicit levels are `ImplicitGodLevels`: region owner 220,
    /// estate manager 210. The manager check is `Permissions.IsEstateManager`
    /// (`Scene.Permissions.cs` 926–938): the module's handler answers
    /// `IsEstateManagerOrOwner` (`PermissionsModule.cs` 674–680), so it
    /// includes the owner even when `region_owner_is_god` is off, and with no
    /// module registered no handler exists and the check answers true for
    /// every agent.
    pub fn rights_god_level(&self, agent: Uuid, level: Option<i32>) -> i32 {
        let mut rights = 0;
        if self.allow_grid_gods && level.is_some_and(|value| value >= GOD_USER_LEVEL) {
            rights = level.unwrap_or_default();
        }
        if rights >= IMPLICIT_REGION_OWNER {
            return rights;
        }
        let (owner, staff) = self.staff_snapshot();
        if self.region_owner_is_god && agent == owner {
            rights = IMPLICIT_REGION_OWNER;
        }
        if rights >= IMPLICIT_ESTATE_MANAGER {
            return rights;
        }
        // No module: `Permissions.IsEstateManager` finds no handler and
        // answers true for every agent; with the module its handler answers
        // `IsEstateManagerOrOwner`, which the snapshot's owner-or-manager
        // test models.
        let manager_answers = self.permissions == StaffPermissions::NoModule
            || agent == owner
            || staff.contains(&agent);
        if self.region_manager_is_god && manager_answers {
            rights = IMPLICIT_ESTATE_MANAGER;
        }
        rights
    }

    /// The `GodController` a viewer's attach builds and the frame carries on
    /// that viewer's link from there (Q858).
    ///
    /// `GodController`'s constructor reads the account level and the six keys
    /// (`GodController.cs` 62–129). The rights level is
    /// [`Self::rights_god_level`]'s answer, and the two keys that fold it are
    /// `automatic_gods` (103–105) and `implicit_gods` (110–112), both read
    /// ungated as the controller reads them itself. The other four reach the
    /// rights level and go no further: `force_grid_gods_only` is folded away
    /// by [`fold_god_flags`], which is the pin's own effect at 84–95, and the
    /// two estate flags are inputs to [`Self::rights_god_level`].
    ///
    /// The controller holds the levels from here on and moves them while the
    /// viewer is attached, so this is the constructor's state and not the
    /// state at any later moment. [`Self::is_god_mode`] is still the
    /// constructor's `IsGod` and not the live flag either of the region's
    /// god-mark readers takes: since Q858's FIX 3 and FIX 4 the pre-check and
    /// the group profile override read the frame's `LiveGodFlags` mirror, which
    /// the frame publishes off a controller built here at attach and moves off
    /// it at every toggle. What the toggle does is recorded in
    /// [docs/found/Q858.md](../../../docs/found/Q858.md).
    ///
    /// The chain carries the account level the constructor stores as
    /// `m_userLevel` (`GodController.cs` 53, 66) beside the two levels it
    /// derives, through `GodController::with_user_level`. The pin's
    /// `ScenePresence` passes `account.UserLevel` in at 1209-1213 — or 0 when
    /// the account could not be read, 1214-1218 — and the level is then the
    /// presence's for as long as it lives: [`Self::god_level`] is the account
    /// cache's answer and expires, while this does not. Two readers need it.
    /// `GroupsModule.CreateGroup` 985 compares `avatar.GodController.UserLevel`
    /// with the configured gate, and it reads the stored level and not the
    /// rights level, so a group gate of 200 admits a grid god whose rights
    /// level was folded down and refuses one whose stored level is below it;
    /// `PermissionsModule.IsGridAdministrator` compares the same field against
    /// 200 while a presence is in front of it (Q912 FIX 7). The frame stores the
    /// controller on the viewer's link and exposes the field through
    /// [`ferroan_scene::TerrainFrame::viewer_level`], the one read of it, which
    /// `group_bridge::group_create` uses to answer the pin's 985.
    pub fn god_controller(&self, agent: Uuid, level: Option<i32>) -> ferroan_scene::GodController {
        ferroan_scene::GodController::new(
            self.rights_god_level(agent, level),
            self.implicit_gods,
            self.automatic_gods,
        )
        // `GodController.cs` 62-66: the constructor's third parameter is the
        // account level and 66 assigns it to `m_userLevel`, the field
        // `IsGridAdministrator` reads off a present agent at
        // `PermissionsModule.cs` 650-652. `level` is that same fetched account
        // — `ScenePresence.cs` 1208-1218 fetches it for every presence and the
        // region installs it here — so an agent with no level yet carries the
        // field default 0 (53), which is below the 200 the pin compares and
        // therefore never an administrator. Q912 FIX 7: the frame carries this
        // controller on the viewer's link and `TerrainFrame::viewer_level`
        // reads the account back off it, so the create gate asks the presence
        // and not the cache.
        .with_user_level(level.unwrap_or_default())
    }

    /// The initial `ScenePresence.IsViewerUIGod` (`GodController.cs`
    /// 116–129): `m_viewergodlevel >= 200`, which the constructor fills from
    /// the rights level under `automatic_gods` alone — the `implicit_gods`
    /// branch (116–120) fills `m_godlevel` and clears `m_forceGodModeAlwaysOn`
    /// instead, and leaves this one at zero.
    ///
    /// This is the answer for an agent the region has not attached, so before
    /// the toggle can have moved anything: it builds [`Self::god_controller`]'s
    /// controller and reads the flag off it, so the region spells the
    /// constructor's value once and not as a second copy of the arithmetic. It
    /// has no caller left, in production or in the tests. FIX 4 moved the
    /// group-profile override onto the frame's `LiveGodFlags` mirror
    /// (`group_bridge.rs` 262-265), the frame's hide checks read the
    /// controller on the viewer's link, and every test below reads
    /// [`ferroan_scene::GodController::viewer_ui_god`] off a controller it
    /// builds with [`Self::god_controller`] rather than off this predicate.
    /// What it answers is still the pin's initial `IsViewerUIGod`, and once a
    /// viewer is attached the live answer is that controller's own flag, which
    /// the toggle moves and this does not.
    pub fn viewer_ui_god(&self, agent: Uuid, level: Option<i32>) -> bool {
        self.god_controller(agent, level).viewer_ui_god()
    }

    /// `ScenePresence.IsGod` at the `GodController`'s construction
    /// (`GodController.cs` 128: `m_godlevel >= 200`), which is the god mark's
    /// gate (`LandManagementModule.cs` 2398) and not the force owner's: 1731
    /// reads `Permissions.IsGod`, [`Self::is_administrator`], and the two
    /// disagree for a grid god who has not turned god mode on.
    ///
    /// The constructor (62–129) fills `m_godlevel` from the rights level under
    /// `implicit_gods` (116–120, which also clears `m_forceGodModeAlwaysOn`)
    /// and under `automatic_gods` (122–126), and leaves it at zero with
    /// neither, so the flag is the rights level at 200 or above with either
    /// key on and false with both off. `UpdateGodLevels` (161–198) then moves
    /// both levels with the viewer's own state — `GrantGodlikePowers`
    /// (`ScenePresence.cs` 5122–5131) calls `RequestGodMode` (213–222) — and
    /// zeroes them both when `CanBeGod` (156–159) says the rights level is
    /// under 200, which the test above already covers.
    ///
    /// Q858 ports that packet, and the controller it moves is
    /// [`Self::god_controller`]'s, which the frame carries on the viewer's
    /// link. This predicate still answers the *constructor's* value, and
    /// neither reader the pin's `IsGod` has outside the frame goes through it
    /// any more: FIX 3 put the god mark's gate (2398) on the viewer's own
    /// controller inside `Scene::apply_god_mark`, and [`god_mark_post`]'s
    /// pre-check on the frame's `LiveGodFlags` mirror (`main.rs` 1434-1437).
    /// What is left is the rule `install_agent_rules` installs on the parcel
    /// map (`main.rs` 320) and the object-owner walk that reads it, at
    /// `scene_object_owner.rs` 197 for the pin's `sp.IsGod` at 1214. That walk
    /// answers the constructor's value where the pin answers the live one;
    /// [docs/found/Q858.md](../../../docs/found/Q858.md) names the divergence
    /// and records what the toggle does to the flag.
    ///
    /// The other flag, `IsViewerUIGod`, is [`Self::viewer_ui_god`]: the same
    /// rights level under `automatic_gods` alone at the constructor, and the
    /// toggle's answer from there on.
    ///
    /// A missing level falls back to the shared admission cache, as
    /// [`Self::is_administrator`] does, so the rule installed on the parcel map
    /// and the controller the frame builds read one level; the attach path
    /// passes the level it fetched, which is the one the pin's controller was
    /// built with.
    pub fn is_god_mode(&self, agent: Uuid, level: Option<i32>) -> bool {
        let level = level.or_else(|| self.cached_level(agent));
        (self.implicit_gods || self.automatic_gods)
            && self.rights_god_level(agent, level) >= GOD_USER_LEVEL
    }

    /// One account level, fetched and cached for every non-nil agent. The
    /// viewer-god flag reads it at attach, the admission lookup and the two
    /// folded rules share the cache, and the region installs it as
    /// `GodController.UserLevel` for the freeze's gate (`LandManagementModule.cs`
    /// 2562), which is the account level with no config in front of it. A
    /// failed lookup reads as no level, as `GetUserAccount` null does at the
    /// GodController construction (`ScenePresence.cs` 1208–1218).
    pub async fn god_level(&self, agent: Uuid) -> Option<i32> {
        if !self.needs_god_level(agent) {
            return None;
        }
        if let Some(level) = self.cached_level(agent) {
            return Some(level);
        }
        let account =
            crate::grid::account_user_level(self.account_uri(), self.scope_id(), agent).await?;
        let level = account.level;
        self.note_account(agent, account);
        Some(level)
    }
}

/// `GodController.ImplicitGodLevels.EstateManager`.
const IMPLICIT_ESTATE_MANAGER: i32 = GOD_USER_LEVEL + 10;
/// `GodController.ImplicitGodLevels.RegionOwner`.
const IMPLICIT_REGION_OWNER: i32 = GOD_USER_LEVEL + 20;

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(allow: bool, owner_god: bool, manager_god: bool, force: bool) -> StaffGate {
        let (allow, owner_god, manager_god) = fold_god_flags(allow, owner_god, manager_god, force);
        let owner = Uuid::from_u128(1);
        let mut gate = StaffGate {
            identities: Arc::new(Mutex::new(EstateIdentities {
                owner,
                managers: Vec::new(),
            })),
            permissions: StaffPermissions::Enforce,
            allow_grid_gods: allow,
            region_owner_is_god: owner_god,
            region_manager_is_god: manager_god,
            automatic_gods: false,
            implicit_gods: false,
            account_uri: String::new(),
            scope_id: Uuid::nil(),
            levels: Arc::new(Mutex::new(LevelCache::default())),
        };
        // The fixture seeds through `set_managers` and not by writing the list
        // itself, so the nil filter that method applies to a store-loaded estate
        // is exercised by every gate this helper builds — the fifty-six call
        // sites below, counted rather than estimated, and fifty-seven gates at
        // run time because one of them sits in a two-iteration loop — and not
        // only by the tests that call it directly. The initializer starts empty
        // rather than carrying the answer, so a
        // `set_managers` that kept nothing would fail this assert instead of
        // matching it. The cap is the half a two-id list cannot reach;
        // `set_managers_drops_nil_ids_and_stops_at_the_cap` drives that.
        gate.set_managers(vec![Uuid::from_u128(2), Uuid::nil()]);
        assert_eq!(gate.managers(), vec![Uuid::from_u128(2)]);
        gate
    }

    /// `CanIssueEstateCommand` with `ownerCommand` false
    /// (`PermissionsModule.cs` 1548-1560): the estate owner, an estate
    /// manager, or an administrator — and the two handler-less modes answer
    /// true for anyone, the nil UUID included (`Scene.Permissions.cs`
    /// 867-880).
    #[test]
    fn estate_commands_need_the_staff_the_owner_or_a_god() {
        let mut gate = sample(false, false, false, false);
        assert!(
            gate.can_issue_estate_command(Uuid::from_u128(1)),
            "the estate owner"
        );
        assert!(
            gate.can_issue_estate_command(Uuid::from_u128(2)),
            "an estate manager"
        );
        assert!(
            !gate.can_issue_estate_command(Uuid::from_u128(3)),
            "a stranger is neither"
        );
        assert!(
            !gate.can_issue_estate_command(Uuid::nil()),
            "IsAdministrator and IsEstateManager each reject nil first"
        );
        // No module: the event has no handler, and the default is true.
        gate.permissions = StaffPermissions::NoModule;
        assert!(gate.can_issue_estate_command(Uuid::from_u128(3)));
        assert!(gate.can_issue_estate_command(Uuid::nil()));
        // Bypass: the module returns its value, which defaults to true (82).
        gate.permissions = StaffPermissions::Bypass;
        assert!(gate.can_issue_estate_command(Uuid::from_u128(3)));
        // A grid god is an administrator (617-631 through IsGridAdministrator
        // 641-660) even outside the estate, at level 200 and above.
        let gate = sample(true, false, false, false);
        gate.note_level(Uuid::from_u128(3), GOD_USER_LEVEL);
        assert!(gate.can_issue_estate_command(Uuid::from_u128(3)));
        gate.note_level(Uuid::from_u128(3), GOD_USER_LEVEL - 1);
        assert!(!gate.can_issue_estate_command(Uuid::from_u128(3)));
        // Without grid gods allowed, the same level is nothing.
        let gate = sample(false, false, false, false);
        gate.note_level(Uuid::from_u128(3), GOD_USER_LEVEL);
        assert!(!gate.can_issue_estate_command(Uuid::from_u128(3)));
    }

    /// `Scene.Permissions.IsAdministrator` (911-923) and `IsGod` (883-895),
    /// the two arms the set-home chain asks in turn (`LandManagementModule.cs`
    /// 2666-2667, Q658b). At this pin the two bodies are byte-identical and
    /// walk the same `OnIsAdministrator` event (160), so one read answers both
    /// arms and the second cannot disagree with the first. What separates this
    /// from [`StaffGate::is_administrator`] is the module, not the event: that
    /// one is the handler's own rules and reports no administrator with no
    /// module registered, while the event has no handler to run and answers
    /// **true** for every agent, the nil UUID included (`Scene.Permissions.cs`
    /// 894, 922). The fixture's `allow-god-without-a-permissions-module` case
    /// is that second half, recorded at the pin.
    #[test]
    fn the_scene_administrator_read_is_the_event_and_not_the_handler() {
        let owner = Uuid::from_u128(1);
        let manager = Uuid::from_u128(2);
        let stranger = Uuid::from_u128(4);
        // The module registered and enforcing: the event reaches the handler,
        // so this is `PermissionsModule.IsAdministrator` (617-631), whose two
        // estate arms each answer under their own key — `m_RegionOwnerIsAdmin`
        // at 622 and `m_RegionManagerIsAdmin` at 625 — and whose last arm is
        // `IsGridAdministrator` (640-660) at a level of 200 and above (652,
        // 656). Neither estate key is on here, so neither estate identity is
        // an administrator and the grid level is the only arm left.
        let gate = sample(true, false, false, false);
        assert!(
            !gate.is_scene_administrator(owner),
            "the owner without its key"
        );
        assert!(
            !gate.is_scene_administrator(manager),
            "the manager without its"
        );
        assert!(!gate.is_scene_administrator(stranger), "a stranger");
        assert!(
            !gate.is_scene_administrator(Uuid::nil()),
            "the handler rejects nil before any rule (619-620)"
        );
        gate.note_level(stranger, GOD_USER_LEVEL);
        assert!(gate.is_scene_administrator(stranger), "a grid god at 200");
        gate.note_level(stranger, GOD_USER_LEVEL - 1);
        assert!(!gate.is_scene_administrator(stranger), "199 is not a god");
        // Each estate key is its own arm, so each is turned on on its own: the
        // owner's makes the owner an administrator and leaves the manager, and
        // the manager's makes the manager one. A handler-less region answers
        // true for all three either way, which is the difference the rest of
        // this test drives.
        let owner_keyed = sample(true, true, false, false);
        assert!(
            owner_keyed.is_scene_administrator(owner),
            "the owner under its key"
        );
        assert!(
            !owner_keyed.is_scene_administrator(manager),
            "the manager under the owner's"
        );
        let manager_keyed = sample(true, false, true, false);
        assert!(
            manager_keyed.is_scene_administrator(manager),
            "the manager under its key"
        );
        // Bypass keeps the module loaded, so the handler still runs and a
        // stranger at 199 is still not an administrator: the difference below
        // is the module and not the ini key.
        let mut bypassed = sample(true, false, false, false);
        bypassed.permissions = StaffPermissions::Bypass;
        bypassed.note_level(stranger, GOD_USER_LEVEL - 1);
        assert!(!bypassed.is_scene_administrator(stranger));
        // No module: the event has no handler and answers true for everyone,
        // while the handler's rules are gone and `is_administrator` reports no
        // administrator for the same agent. That difference is the whole
        // reason the chain asks this read and not the other.
        let mut handlerless = sample(true, false, false, false);
        handlerless.permissions = StaffPermissions::NoModule;
        assert!(handlerless.is_scene_administrator(stranger));
        assert!(handlerless.is_scene_administrator(owner));
        assert!(
            handlerless.is_scene_administrator(Uuid::nil()),
            "the handler-less event answers for the nil UUID too (894, 922)"
        );
        assert!(!handlerless.is_administrator(stranger));
        assert!(!handlerless.is_administrator(Uuid::nil()));
    }

    /// The `estateaccessdelta` manager ladder (Q617), in the pin's order: the
    /// outer gate's silent drop (`LLClientView.cs` 11149), the owner drop
    /// (816–817), the owner-only gate's alert (1206–1210), the add with the
    /// cap and the two ignores (1212–1242 through `EstateSettings.cs`
    /// 362–369), and the remove with neither (1244–1262 through
    /// `EstateSettings.cs` 371–374). The committed list is visible to every
    /// clone of the gate — the shared identities' whole reason — so the last
    /// read runs through a clone taken before the delta.
    #[test]
    fn estate_access_delta_ladders_the_owner_admin_and_manager() {
        let owner = Uuid::from_u128(1);
        let manager = Uuid::from_u128(2);
        let stranger = Uuid::from_u128(3);
        let added = Uuid::from_u128(10);
        let invoice = Uuid::from_u128(77);

        // The outer gate: a stranger's delta is the pin's silent return — no
        // alert, no list, and the list unmoved.
        let gate = sample(false, false, false, false);
        let send = gate.estate_access_delta(stranger, invoice, MANAGER_ADD as i16, added);
        assert_eq!(send, EstateDeltaSend::default());
        assert_eq!(gate.managers(), vec![manager]);

        // The owner-only gate: an estate manager who is not the owner or an
        // administrator is told the method failed, and the list is unchanged.
        let send = gate.estate_access_delta(manager, invoice, MANAGER_ADD as i16, added);
        assert_eq!(send.alert.as_deref(), Some(PERMISSIONS_ALERT));
        assert!(send.managers.is_none(), "a refused delta answers no list");
        assert_eq!(gate.managers(), vec![manager]);

        // The owner adds: no alert, the changed list answers with the
        // request's invoice, and a clone taken before the delta sees the
        // commit — the admission, caps and dispatch clones all read through
        // the same identities.
        let clone = gate.clone();
        let send = gate.estate_access_delta(owner, invoice, MANAGER_ADD as i16, added);
        assert_eq!(send.alert, None);
        let reply = send.managers.expect("the owner's add answers");
        assert_eq!(reply.invoice, invoice);
        assert_eq!(reply.managers, vec![manager, added]);
        assert_eq!(clone.managers(), vec![manager, added]);
        assert!(clone.is_estate_staff(added), "the later gate reads see it");

        // A grid god the estate does not know is an administrator, so the
        // owner-only gate passes on the administrator arm (617–631 through
        // IsGridAdministrator 641–660).
        let gate = sample(true, false, false, false);
        let god = Uuid::from_u128(4);
        gate.note_level(god, GOD_USER_LEVEL);
        let send = gate.estate_access_delta(god, invoice, MANAGER_ADD as i16, added);
        assert_eq!(send.alert, None);
        assert_eq!(
            send.managers
                .expect("the administrator's add answers")
                .managers,
            vec![manager, added]
        );

        // `region_manager_is_god` makes the estate manager an administrator,
        // so the same manager who drew the alert above now passes.
        let gate = sample(false, false, true, false);
        let send = gate.estate_access_delta(manager, invoice, MANAGER_ADD as i16, added);
        assert_eq!(send.alert, None);
        assert_eq!(
            send.managers
                .expect("the manager-as-administrator answers")
                .managers,
            vec![manager, added]
        );
    }

    /// The commit and the hand-off of it are **one ordered step** (Q617).
    ///
    /// Each login is served by its own task and the region spawns one per
    /// accepted agent, so two circuits reach the dispatch closure at once. With
    /// the commit and the frame post as two steps — what that closure ran before
    /// — they can be taken in one order and queued in the other, and the frame
    /// would then install the earlier list last: the parcel map's estate row
    /// mirror would hold a list older than the gate's until the next delta, and
    /// the parcel edits' `IsEstateManagerOrOwner` read would refuse a manager
    /// the gate had just admitted. The pin has no such window, because every one
    /// of its reads goes through the one live `EstateSettings`.
    ///
    /// Deterministic rather than a race reproduction. The first task stops
    /// inside its callback with the lock still held, so the second cannot commit
    /// at all until the test releases it; no scheduling decides the outcome.
    /// Under two steps the second task's commit would land while the first was
    /// still inside its callback, and the order assertion below would have
    /// nothing to hold.
    #[test]
    fn estate_access_delta_posted_holds_the_commit_across_the_post() {
        use std::sync::mpsc::{self, RecvTimeoutError};
        use std::time::{Duration, Instant};

        let owner = Uuid::from_u128(1);
        let already = Uuid::from_u128(2);
        let first = Uuid::from_u128(10);
        let second = Uuid::from_u128(11);
        let invoice = Uuid::from_u128(77);
        let gate = sample(false, false, false, false);
        assert_eq!(gate.managers(), vec![already], "the helper's own list");

        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let (order_tx, order_rx) = mpsc::channel::<&'static str>();

        let a = gate.clone();
        let first_tx = order_tx.clone();
        let first_handle = std::thread::spawn(move || {
            a.estate_access_delta_posted(owner, invoice, MANAGER_ADD as i16, first, |send| {
                assert_eq!(
                    send.managers.expect("the owner's add answers").managers,
                    vec![already, first]
                );
                entered_tx
                    .send(())
                    .expect("the test is waiting for the post");
                release_rx.recv().expect("the test releases the first task");
                first_tx.send("A").expect("the order channel is live");
                "A"
            })
        });

        entered_rx
            .recv()
            .expect("the first task reaches its callback");

        // The second task cannot commit while the first still holds the lock.
        // It announces itself before entering, so the wait below is a wait on a
        // task that has started and is known to be inside the call rather than
        // one that has not been scheduled yet; the bound is not what makes this
        // deterministic, because the first task is inside its callback and will
        // not leave until the test lets it, so a reply here means the lock was
        // released before the hand-off.
        let (started_tx, started_rx) = mpsc::channel();
        let b = gate.clone();
        let second_tx = order_tx.clone();
        let second_handle = std::thread::spawn(move || {
            started_tx
                .send(())
                .expect("the test is watching for the second task");
            b.estate_access_delta_posted(owner, invoice, MANAGER_ADD as i16, second, |send| {
                assert_eq!(
                    send.managers.expect("the owner's add answers").managers,
                    vec![already, first, second],
                    "the second commit sees the first: the two are one ordered step"
                );
                second_tx.send("B").expect("the order channel is live");
                "B"
            })
        });
        started_rx.recv().expect("the second task enters");

        match order_rx.recv_timeout(Duration::from_millis(500)) {
            Ok(who) => panic!(
                "the {who} delta reached its callback while the first still held the \
                 identities lock, so the commit and the hand-off are two steps"
            ),
            Err(RecvTimeoutError::Timeout) => {}
            Err(other) => panic!("the order channel failed: {other:?}"),
        }
        // Still inside the call, and so not committed: it is parked on the lock
        // the first task holds. This is the reading the gate's own list cannot
        // give from here — `managers()` takes that same lock, and calling it
        // before the release below would block on the very task being waited
        // for, which is a hang and not a failure.
        assert!(
            !second_handle.is_finished(),
            "the second task returned while the first still held the identities lock"
        );

        release_tx
            .send(())
            .expect("the test releases the first task");
        let started = Instant::now();
        assert_eq!(first_handle.join().expect("the first task's callback"), "A");
        assert_eq!(
            second_handle.join().expect("the second task's callback"),
            "B"
        );
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "both tasks finished"
        );

        // The hand-off order was the commit order, so the list the frame was
        // handed last is the gate's own.
        assert_eq!(order_rx.recv().expect("A's hand-off"), "A");
        assert_eq!(order_rx.recv().expect("B's hand-off"), "B");
        assert_eq!(gate.managers(), vec![already, first, second]);
    }

    /// The owner drop (816–817): a delta naming the estate owner is the
    /// pin's silent return before the request ever queues — whatever the
    /// actor and the bits — and the owner is not on the manager list to
    /// begin with, so nothing changes.
    #[test]
    fn estate_access_delta_drops_the_owner_as_target() {
        let owner = Uuid::from_u128(1);
        let gate = sample(false, false, false, false);
        let invoice = Uuid::from_u128(77);
        let send = gate.estate_access_delta(owner, invoice, MANAGER_ADD as i16, owner);
        assert_eq!(send, EstateDeltaSend::default());
        let send = gate.estate_access_delta(owner, invoice, MANAGER_REMOVE as i16, owner);
        assert_eq!(send, EstateDeltaSend::default());
        // A stranger naming the owner is dropped by the outer gate first, and
        // answers the same silence; the drop's own proof is the owner's add
        // below changing nothing.
        let send = gate.estate_access_delta(Uuid::from_u128(3), invoice, MANAGER_ADD as i16, owner);
        assert_eq!(send, EstateDeltaSend::default());
        assert_eq!(gate.managers(), vec![Uuid::from_u128(2)]);
    }

    /// The fan-out facts (Q719): the gate builds them only for a send that is
    /// not a drop and only when one of the two `doOtherEstates` bits (920) is
    /// set, and the region's admission reads exactly that test to decide whether
    /// a verdict takes a queue slot
    /// (`crates/ferroan-region/src/main.rs`). So this pins the answers the
    /// admission turns on — no facts for a routed delta carrying neither
    /// modifier, facts for one carrying either, none for a drop — and the two
    /// manager flags the arms set when their loop ran, plus the administrator
    /// read (927) that short-circuits every per-estate filter the walk runs
    /// (951–952).
    #[test]
    fn estate_access_delta_carries_the_fan_out_facts_only_with_a_modifier_bit() {
        let owner = Uuid::from_u128(1);
        let manager = Uuid::from_u128(2);
        let stranger = Uuid::from_u128(3);
        let added = Uuid::from_u128(10);
        let invoice = Uuid::from_u128(77);

        // Neither modifier: a routed delta carries no facts, so the region
        // spends no queue slot on a walk that would change nothing.
        let gate = sample(false, false, false, false);
        let send = gate.estate_access_delta(owner, invoice, MANAGER_ADD as i16, added);
        assert!(!send.is_drop());
        assert!(
            send.fan_out.is_none(),
            "a delta with neither bit walks nothing"
        );

        // Bit 1 alone beside a routed bit: the facts, with the requester's
        // administrator read (927) false in enforcement and the manager add's
        // flag set because the arm ran past the owner-only gate (1206–1210) and
        // the cap (1214–1222).
        let send = gate.estate_access_delta(owner, invoice, (MANAGER_ADD | 1) as i16, added);
        let facts = send
            .fan_out
            .expect("bit 1 beside a routed bit carries the facts");
        assert_eq!(facts.agent, owner);
        assert_eq!(facts.target, added);
        assert!(!facts.is_admin, "the owner is not an administrator here");
        assert!(facts.manager_add, "the add arm ran");
        assert!(!facts.manager_remove);
        assert_eq!(
            gate.managers(),
            vec![manager, added],
            "the arm still commits"
        );

        // Bit 2 alone carries the same facts — 920 tests the two together — and
        // the remove arm sets its own flag with no cap in front of it (1244).
        let gate = sample(false, false, false, false);
        let send = gate.estate_access_delta(owner, invoice, (MANAGER_REMOVE | 2) as i16, manager);
        let facts = send.fan_out.expect("bit 2 alone carries the facts");
        assert!(facts.manager_remove);
        assert!(!facts.manager_add);
        assert!(gate.managers().is_empty(), "the remove arm commits");

        // The two modifiers alone route nothing: every branch tests its own bit
        // (960, 995, 1015, 1047, 1067, 1159, 1212, 1244), so the request drops
        // and the drop carries no facts — the gate builds them after its
        // routed-bits test.
        let gate = sample(false, false, false, false);
        let send = gate.estate_access_delta(owner, invoice, (1 | 2) as i16, added);
        assert!(send.is_drop());
        assert!(send.fan_out.is_none(), "a drop never carries the facts");
        assert_eq!(gate.managers(), vec![manager], "and nothing commits");

        // A stranger drops at the outer gate (11149) and a delta naming the
        // owner drops at 816–817, both with the bits set: each answers the
        // default send, the facts included.
        let gate = sample(false, false, false, false);
        let send = gate.estate_access_delta(stranger, invoice, (MANAGER_ADD | 1) as i16, added);
        assert_eq!(send, EstateDeltaSend::default());
        let send = gate.estate_access_delta(owner, invoice, (MANAGER_ADD | 2) as i16, owner);
        assert_eq!(send, EstateDeltaSend::default());

        // The owner-only gate's refusal (1206–1210) is not a drop: the send
        // carries the alert, no list, and the facts with both manager flags
        // false — the shape 1209's `continue` leaves, where the allow, group and
        // ban loops before it are the ones that ran and marked `changed`.
        let gate = sample(false, false, false, false);
        let send = gate.estate_access_delta(manager, invoice, (MANAGER_ADD | 1) as i16, added);
        assert_eq!(send.alert.as_deref(), Some(PERMISSIONS_ALERT));
        assert!(send.managers.is_none());
        let facts = send.fan_out.expect("the refusal still carries the facts");
        assert_eq!(facts.agent, manager);
        assert!(
            !facts.manager_add && !facts.manager_remove,
            "the arm never ran"
        );
        assert_eq!(
            gate.managers(),
            vec![manager],
            "the refusal commits nothing"
        );

        // The administrator read is the permissions world's, the same fold as
        // the ban target's at 1068: `region_manager_is_god` makes the estate
        // manager an administrator, and the facts say so.
        let gate = sample(false, false, true, false);
        let send = gate.estate_access_delta(manager, invoice, (ALLOW_ADD | 1) as i16, added);
        assert!(send.fan_out.expect("the facts").is_admin);
    }

    /// The full list (`Constants.MaxEstateManagers`, `Constants.cs` 38 and
    /// 104): the add alerts "Estate Managers list is full" (1214–1221),
    /// commits nothing and answers no list — the pin queues no
    /// `sendManagers` entry, so the idle flush (886–889) has nothing to send
    /// this client — and the list stays at the cap. The remove has no cap
    /// (1244–1262) and still answers the list it leaves.
    #[test]
    fn estate_access_delta_alerts_when_the_list_is_full() {
        let owner = Uuid::from_u128(1);
        let invoice = Uuid::from_u128(77);
        let full: Vec<Uuid> = (100..100 + MAX_ESTATE_MANAGERS as u128)
            .map(Uuid::from_u128)
            .collect();
        let mut gate = sample(false, false, false, false);
        gate.set_managers(full.clone());
        let send =
            gate.estate_access_delta(owner, invoice, MANAGER_ADD as i16, Uuid::from_u128(999));
        assert_eq!(send.alert.as_deref(), Some(MANAGERS_FULL_ALERT));
        assert!(send.managers.is_none(), "the full add answers no list");
        assert_eq!(gate.managers(), full, "the list stays at the cap");

        // Both bits in one request: the full add alerts, the remove runs
        // (1244–1262 has no cap check) and the one answer carries the alert
        // and the list the remove left, as the pin's single `sendManagers`
        // entry would. A fresh gate, the case above committed nothing.
        let mut gate = sample(false, false, false, false);
        gate.set_managers(full.clone());
        let send = gate.estate_access_delta(
            owner,
            invoice,
            MANAGER_ADD as i16 | MANAGER_REMOVE as i16,
            full[0],
        );
        assert_eq!(send.alert.as_deref(), Some(MANAGERS_FULL_ALERT));
        let reply = send.managers.expect("the remove answers");
        assert_eq!(reply.managers, full[1..]);

        // The remove alone answers the list it leaves with no alert, cap or
        // absence check anywhere.
        let mut gate = sample(false, false, false, false);
        gate.set_managers(full.clone());
        let send = gate.estate_access_delta(owner, invoice, MANAGER_REMOVE as i16, full[5]);
        assert_eq!(send.alert, None);
        let mut expected = full.clone();
        expected.remove(5);
        assert_eq!(
            send.managers.expect("the remove answers").managers,
            expected
        );
    }

    /// The two bounds [`StaffGate::set_managers`] applies to a list the store
    /// handed it, which no list the delta tests above is handed can reach: the
    /// nil id a settings row can carry is dropped, and the list stops at
    /// `Constants.MaxEstateManagers` (`Constants.cs` 38,
    /// [`MAX_ESTATE_MANAGERS`]) however long what arrived is. [`sample`] seeds
    /// through the nil half with a two-id list, so this drives the cap: 22 ids
    /// in with one nil among them, 20 out in the order they arrived. The expected
    /// list is written out rather than recomputed with the same filter and `take`
    /// the implementation uses, so the test cannot agree with a broken filter by
    /// construction.
    #[test]
    fn set_managers_drops_nil_ids_and_stops_at_the_cap() {
        let mut gate = sample(false, false, false, false);
        let ids: Vec<Uuid> = (101..=121).map(Uuid::from_u128).collect();
        let mut seeded = vec![ids[0], Uuid::nil()];
        seeded.extend_from_slice(&ids[1..]);
        assert_eq!(
            seeded.len(),
            MAX_ESTATE_MANAGERS + 2,
            "the list handed in is two past the cap"
        );
        gate.set_managers(seeded);
        let want: Vec<Uuid> = (101u128..=100 + MAX_ESTATE_MANAGERS as u128)
            .map(Uuid::from_u128)
            .collect();
        assert_eq!(
            gate.managers(),
            want,
            "the nil is dropped and the list stops at the cap, in arrival order"
        );
        // The filter runs before the cap, so a nil is dropped and never occupies a
        // slot. This leg shows only that nils are never kept: every id it hands in
        // is nil, so a take-then-filter order would end empty here too. The leg
        // above is what pins the order: of 22 ids carrying one nil, this order
        // keeps 20 ending at 120 and the other keeps 19 ending at 119, measured by
        // swapping the two combinators.
        gate.set_managers(vec![Uuid::nil(); MAX_ESTATE_MANAGERS + 5]);
        assert!(gate.managers().is_empty(), "every id handed in was nil");
    }

    /// The add's two ignores (`EstateSettings.AddEstateManager` 362–369):
    /// the zero id and an id already on the list commit nothing, but the
    /// pin's add branch still queues the reply (1236–1238 run whatever
    /// `AddEstateManager` did), so the viewer gets the unchanged list.
    #[test]
    fn estate_access_delta_add_answers_the_unchanged_list_for_zero_and_duplicate() {
        let owner = Uuid::from_u128(1);
        let manager = Uuid::from_u128(2);
        let invoice = Uuid::from_u128(77);
        let gate = sample(false, false, false, false);
        let send = gate.estate_access_delta(owner, invoice, MANAGER_ADD as i16, Uuid::nil());
        assert_eq!(send.alert, None);
        assert_eq!(
            send.managers.expect("the zero add answers").managers,
            vec![manager]
        );
        assert_eq!(
            gate.managers(),
            vec![manager],
            "the zero id commits nothing"
        );
        let send = gate.estate_access_delta(owner, invoice, MANAGER_ADD as i16, manager);
        assert_eq!(send.alert, None);
        assert_eq!(
            send.managers.expect("the duplicate add answers").managers,
            vec![manager]
        );
        assert_eq!(
            gate.managers(),
            vec![manager],
            "the duplicate commits nothing"
        );
    }

    /// The remove (`EstateSettings.RemoveEstateManager` 371–374): `List.Remove`
    /// takes the first occurrence and does nothing when the id is absent, and
    /// the pin answers the list either way (1258–1260). The first-occurrence
    /// rule is only observable on a store-loaded list carrying a duplicate —
    /// the add's duplicate rule keeps at most one — so the test installs one
    /// through `set_managers`, which filters nil and the cap but not a
    /// duplicate id.
    #[test]
    fn estate_access_delta_remove_takes_the_first_and_noops_when_absent() {
        let owner = Uuid::from_u128(1);
        let absent = Uuid::from_u128(55);
        let invoice = Uuid::from_u128(77);
        let gate = sample(false, false, false, false);
        let send = gate.estate_access_delta(owner, invoice, MANAGER_REMOVE as i16, absent);
        assert_eq!(send.alert, None, "an absent id is not an error");
        assert_eq!(
            send.managers.expect("the absent remove answers").managers,
            vec![Uuid::from_u128(2)],
            "the list comes back unchanged"
        );
        let send =
            gate.estate_access_delta(owner, invoice, MANAGER_REMOVE as i16, Uuid::from_u128(2));
        assert!(
            send.managers
                .expect("the remove answers")
                .managers
                .is_empty()
        );
        assert!(gate.managers().is_empty());

        // The duplicate list: the first occurrence goes.
        let twice = Uuid::from_u128(66);
        let mut gate = sample(false, false, false, false);
        gate.set_managers(vec![twice, twice, Uuid::from_u128(2)]);
        let send = gate.estate_access_delta(owner, invoice, MANAGER_REMOVE as i16, twice);
        assert_eq!(
            send.managers.expect("the remove answers").managers,
            vec![twice, Uuid::from_u128(2)],
            "List.Remove takes the first occurrence"
        );
    }

    /// Both manager bits in one request (768): the pin adds then removes, and
    /// the client's one `sendManagers` entry answers once with the final list
    /// (1212–1262, flush 886–889). Ferroan answers each delta as it runs, and
    /// one request carrying both bits is one delta: one answer, the list
    /// after both.
    #[test]
    fn estate_access_delta_both_bits_answer_once_with_the_final_list() {
        let owner = Uuid::from_u128(1);
        let added = Uuid::from_u128(10);
        let invoice = Uuid::from_u128(77);
        let gate = sample(false, false, false, false);
        // Add then remove the same id: the list is what it was, one answer.
        let send = gate.estate_access_delta(
            owner,
            invoice,
            MANAGER_ADD as i16 | MANAGER_REMOVE as i16,
            added,
        );
        assert_eq!(send.alert, None);
        assert_eq!(
            send.managers.expect("both bits answer once").managers,
            vec![Uuid::from_u128(2)]
        );
        assert_eq!(gate.managers(), vec![Uuid::from_u128(2)]);
        // Both branches run on the one user id, as the pin's two `if`s do:
        // the add finds the manager already on the list (the duplicate rule)
        // and the remove then takes it off.
        let send = gate.estate_access_delta(
            owner,
            invoice,
            MANAGER_ADD as i16 | MANAGER_REMOVE as i16,
            Uuid::from_u128(2),
        );
        assert_eq!(send.alert, None);
        assert!(
            send.managers
                .expect("both bits answer once")
                .managers
                .is_empty()
        );
        assert!(gate.managers().is_empty());
        // The add alone, then the remove alone, on a fresh gate.
        let gate = sample(false, false, false, false);
        let send = gate.estate_access_delta(owner, invoice, MANAGER_ADD as i16, added);
        assert_eq!(
            send.managers.expect("the add answers").managers,
            vec![Uuid::from_u128(2), added]
        );
        let send =
            gate.estate_access_delta(owner, invoice, MANAGER_REMOVE as i16, Uuid::from_u128(2));
        assert_eq!(
            send.managers.expect("the remove answers").managers,
            vec![added]
        );
    }

    /// The bits this row does not carry: bits 1 and 2 set the pin's
    /// `doOtherEstates` (920) and run no branch of their own, and 1024 only
    /// clears `needReply` (919), so a request carrying neither a manager, ban,
    /// allow nor group bit produces nothing on either side — not a divergence,
    /// the two agreeing. The ban bits (64 and 128) left this list when Q618
    /// routed them, the allow bits (4 and 8) when Q619 did, and the group bits
    /// (16 and 32) when Q620 did: each delta carries its payload, which the
    /// fixture's recorded rows replay against the pin's own runs. No
    /// owner-only refusal is owed for the remaining bits
    /// either: the pin guards that gate with `(estateAccessType & (256 |
    /// 512)) != 0` at 1206, so a request carrying neither manager bit never
    /// reaches it, which is the pin's own words at 1203–1204 ("A request
    /// without them was handled above and gets no owner-only refusal"). The
    /// silent drop is therefore the answer for every actor, and a fixture
    /// row asserting an alert here would assert a refusal the pin does not
    /// send.
    #[test]
    fn estate_access_delta_other_bits_do_nothing() {
        let owner = Uuid::from_u128(1);
        let invoice = Uuid::from_u128(77);
        let gate = sample(false, false, false, false);
        // A negative type is not in the list: the pin's bit tests
        // (`estateAccessType & (256 | 512)`) run the same arms as 768 for
        // -1, and its `doOtherEstates` test runs the fan-out this row does
        // not port, so the value has no behaviour of its own to pin.
        for bits in [0i16, 1, 2, 3, 1024, 1027] {
            let send = gate.estate_access_delta(owner, invoice, bits, Uuid::from_u128(10));
            assert_eq!(send, EstateDeltaSend::default(), "bits {bits}");
        }
        assert_eq!(gate.managers(), vec![Uuid::from_u128(2)]);
    }

    /// Q619's routing, above the ban routing below: the allow bits carry their
    /// payload and neither the manager nor the ban bits ever do, the two flags
    /// and `needReply` come from the bits alone, and the branch reads no
    /// permission at all — so unlike the ban add's target read (1068) there is
    /// nothing here for a permissions world to answer, and no alert can come
    /// from the allow bits alone. What the payload commits is the frame's claim
    /// (`crates/ferroan-scene/src/frame/tests/estate_access.rs`); here the
    /// shape and the silence are the claim. The last leg is the one combination
    /// no recorded row carries: a manager bit joining an allow bit, where the
    /// owner-only gate (1206–1210) refuses the actor *after* the allow branch
    /// has run, and the refusal carries the payload beside its alert.
    #[test]
    fn estate_access_delta_allow_bits_route_the_payload() {
        let owner = Uuid::from_u128(1);
        let manager = Uuid::from_u128(2);
        let stranger = Uuid::from_u128(3);
        let invoice = Uuid::from_u128(77);
        let target = Uuid::from_u128(10);
        let gate = sample(false, false, false, false);

        let send = gate.estate_access_delta(owner, invoice, ALLOW_ADD as i16, target);
        assert!(
            send.alert.is_none() && send.managers.is_none() && send.bans.is_none(),
            "the allow add carries the access payload and nothing else"
        );
        let access = send.access.expect("the add bit routes");
        assert_eq!((access.invoice, access.target), (invoice, target));
        assert!(
            access.add && !access.remove && access.need_reply,
            "the add's flags"
        );

        let send = gate.estate_access_delta(
            owner,
            invoice,
            ALLOW_REMOVE as i16 | NO_REPLY as i16,
            target,
        );
        let access = send.access.expect("the remove bit routes");
        assert!(
            !access.add && access.remove && !access.need_reply,
            "the reply bit"
        );

        let send = gate.estate_access_delta(
            owner,
            invoice,
            ALLOW_ADD as i16 | ALLOW_REMOVE as i16,
            target,
        );
        let access = send.access.expect("both bits route one delta");
        assert!(
            access.add && access.remove,
            "the pin's order in one payload"
        );

        // The three are separate arms of the pin's worker (960, 1067, 1212),
        // not one: neither of the other two carries an access payload, and
        // the allow bits carry no ban payload.
        let send = gate.estate_access_delta(owner, invoice, MANAGER_ADD as i16, target);
        assert!(
            send.access.is_none(),
            "the manager bits carry no access payload"
        );
        let send = gate.estate_access_delta(owner, invoice, BAN_ADD as i16, target);
        assert!(
            send.access.is_none(),
            "the ban bits carry no access payload"
        );

        // No owner-only refusal for the allow bits (1203–1206): the estate
        // manager passes the outer gate and reaches the branch, while a
        // stranger does not pass the outer gate at all and is the silent
        // drop. The fixture's rows carry both worlds' answers.
        let send = gate.estate_access_delta(manager, invoice, ALLOW_ADD as i16, target);
        assert_eq!(send.alert, None, "the manager is not refused");
        assert!(send.access.expect("the manager's add routes").add);
        let send = gate.estate_access_delta(stranger, invoice, ALLOW_ADD as i16, target);
        assert_eq!(send, EstateDeltaSend::default(), "the stranger is dropped");

        // The owner-only gate fires when a manager bit joins the allow bits,
        // and it runs *after* the allow branch (1206–1210, whose guard is the
        // manager bits alone), so the refusal carries the payload the branch
        // already committed and queued: the pin's `continue` there leaves the
        // reply for the flush (990–991), the shape Q618's entry records for the
        // ban bits. No recorded row carries this combination — the fixture's
        // allow table has no manager bit and the frame replay asserts that — so
        // the carry is pinned here and nowhere else, and dropping `access` from
        // that return would leave the suite green.
        let send = gate.estate_access_delta(
            manager,
            invoice,
            ALLOW_ADD as i16 | MANAGER_ADD as i16,
            target,
        );
        assert_eq!(send.alert.as_deref(), Some(PERMISSIONS_ALERT));
        let access = send.access.expect("the refusal carries the allow payload");
        assert_eq!((access.invoice, access.target), (invoice, target));
        assert!(access.add && !access.remove, "the add's flags");
        assert!(access.need_reply, "919: the reply bit is clear");
        assert!(
            send.bans.is_none() && send.managers.is_none(),
            "the refusal carries no ban payload and no manager reply"
        );

        let send = gate.estate_access_delta(
            manager,
            invoice,
            ALLOW_REMOVE as i16 | MANAGER_REMOVE as i16,
            target,
        );
        let access = send.access.expect("the remove bit rides the refusal too");
        assert!(!access.add && access.remove, "the remove's flags");

        // The owner passes the same gate, so the same bits commit the allow
        // entry and the manager add beside it with no alert. A fresh gate: the
        // leg above committed nothing, but the one before it committed
        // `target` onto the manager list.
        let gate = sample(false, false, false, false);
        let other = Uuid::from_u128(11);
        let send =
            gate.estate_access_delta(owner, invoice, ALLOW_ADD as i16 | MANAGER_ADD as i16, other);
        assert_eq!(send.alert, None, "the owner is not refused");
        assert!(send.access.expect("the owner's add routes").add);
        assert_eq!(
            send.managers.expect("the manager add commits").managers,
            vec![manager, other]
        );

        // The owner drop (816–817) is not a gate and runs before the bits, so
        // naming the estate owner as the target answers nothing on either
        // allow branch.
        for bits in [ALLOW_ADD as i16, ALLOW_REMOVE as i16] {
            let send = gate.estate_access_delta(owner, invoice, bits, owner);
            assert_eq!(send, EstateDeltaSend::default(), "bits {bits}");
        }
    }

    /// Q620's routing, between the allow and ban tests: the group bits carry
    /// their payload and no other bit's ever does, the two flags come from the
    /// bits alone, and — the one thing this payload does not carry — the 1024
    /// no-reply bit conditions nothing here, because the pin's group branches
    /// write `sendGroups` at 1043 and 1063 without reading `needReply` the way
    /// the allow (990–991, 1011–1012) and ban (1155–1156, 1198–1199) branches
    /// do. So [`EstateGroupsDelta`] has no `need_reply` field, and a delta
    /// carrying 1024 beside 16 routes exactly the delta 16 alone routes; the
    /// fixture's `owner-adds-no-reply`, `owner-removes-no-reply` and
    /// `owner-adds-full-no-reply` rows are the three that witness it on the
    /// wire, and the third is the row's own closing case. The branch reads no
    /// permission at all — unlike the ban add's target read at 1068 — so no
    /// permissions world answers anything here and no alert can come from the
    /// group bits alone. What the payload commits is the frame's claim
    /// (`crates/ferroan-scene/src/frame/tests/estate_groups.rs`); here the shape
    /// and the silence are the claim.
    #[test]
    fn estate_access_delta_group_bits_route_the_payload() {
        let owner = Uuid::from_u128(1);
        let manager = Uuid::from_u128(2);
        let stranger = Uuid::from_u128(3);
        let invoice = Uuid::from_u128(77);
        let target = Uuid::from_u128(10);
        let gate = sample(false, false, false, false);

        let send = gate.estate_access_delta(owner, invoice, GROUP_ADD as i16, target);
        assert!(
            send.alert.is_none()
                && send.managers.is_none()
                && send.access.is_none()
                && send.bans.is_none(),
            "the group add carries the groups payload and nothing else"
        );
        let groups = send.groups.expect("the add bit routes");
        assert_eq!((groups.invoice, groups.target), (invoice, target));
        assert!(groups.add && !groups.remove, "the add's flags");

        let send = gate.estate_access_delta(
            owner,
            invoice,
            GROUP_REMOVE as i16 | NO_REPLY as i16,
            target,
        );
        let groups = send.groups.expect("the remove bit routes");
        assert!(
            !groups.add && groups.remove,
            "the remove's flags, and 1024 changed nothing"
        );

        let send = gate.estate_access_delta(
            owner,
            invoice,
            GROUP_ADD as i16 | GROUP_REMOVE as i16,
            target,
        );
        let groups = send.groups.expect("both bits route one delta");
        assert!(
            groups.add && groups.remove,
            "the pin's order in one payload"
        );

        // The four are separate arms of the pin's worker (960, 1015, 1067,
        // 1212), not one: no other bit carries a groups payload.
        for bits in [MANAGER_ADD as i16, ALLOW_ADD as i16, BAN_ADD as i16] {
            let send = gate.estate_access_delta(owner, invoice, bits, target);
            assert!(send.groups.is_none(), "bits {bits} carry no groups payload");
        }

        // No owner-only refusal for the group bits (1203–1206): the estate
        // manager passes the outer gate and reaches the branch, while a
        // stranger does not pass the outer gate at all and is the silent drop.
        // The fixture's rows carry both worlds' answers.
        let send = gate.estate_access_delta(manager, invoice, GROUP_ADD as i16, target);
        assert_eq!(send.alert, None, "the manager is not refused");
        assert!(send.groups.expect("the manager's add routes").add);
        let send = gate.estate_access_delta(stranger, invoice, GROUP_ADD as i16, target);
        assert_eq!(send, EstateDeltaSend::default(), "the stranger is dropped");

        // The owner-only gate fires when a manager bit joins a group bit, and it
        // runs *after* the group branch (1206–1210, whose guard is the manager
        // bits alone), so the refusal carries the payload the branch already
        // queued: the pin's `continue` there leaves the code-2 reply for the
        // flush (891–895). The fixture's `manager-adds-group-and-manager` row
        // carries this combination in all three worlds. The pin's own comment
        // at 1202–1205 promises it — "an estate manager who changes access,
        // groups or bans is not told it failed" — which is true of the group
        // reply riding beside the refusal and false of the manager bit itself.
        let send = gate.estate_access_delta(
            manager,
            invoice,
            GROUP_ADD as i16 | MANAGER_ADD as i16,
            target,
        );
        assert_eq!(send.alert.as_deref(), Some(PERMISSIONS_ALERT));
        let groups = send.groups.expect("the refusal carries the groups payload");
        assert_eq!((groups.invoice, groups.target), (invoice, target));
        assert!(groups.add && !groups.remove, "the add's flags");
        assert!(
            send.access.is_none() && send.bans.is_none(),
            "the refusal carries no allow or ban payload"
        );
        assert!(
            send.managers.is_none(),
            "the refused manager bit commits nothing"
        );

        // The owner drop (816–817) is not a gate and runs before the bits, so
        // naming the estate owner as the target answers nothing on either
        // group branch.
        for bits in [GROUP_ADD as i16, GROUP_REMOVE as i16] {
            let send = gate.estate_access_delta(owner, invoice, bits, owner);
            assert_eq!(send, EstateDeltaSend::default(), "bits {bits}");
        }
    }

    /// Q618's routing, beside the drop list above: the ban bits carry their
    /// payload and the manager bits never do, the add/remove/needReply flags
    /// come from the bits alone, and the target read asks only on the add —
    /// the pin's remove branch (1159-1200) has no administrator read, so a
    /// remove-only delta never consults the permissions side. What the
    /// payload's target answer is in each world the recorded fixture rows
    /// compare; here the shape and the silence are the claim.
    #[test]
    fn estate_access_delta_ban_bits_route_the_payload() {
        let owner = Uuid::from_u128(1);
        let invoice = Uuid::from_u128(77);
        let target = Uuid::from_u128(10);
        let gate = sample(false, false, false, false);

        let send = gate.estate_access_delta(owner, invoice, 64, target);
        assert!(
            send.alert.is_none() && send.managers.is_none(),
            "the ban add"
        );
        let bans = send.bans.expect("the add bit routes");
        assert_eq!((bans.invoice, bans.target), (invoice, target));
        assert!(
            bans.add && !bans.remove && bans.need_reply,
            "the add's flags"
        );

        let send = gate.estate_access_delta(owner, invoice, 128 | 1024, target);
        let bans = send.bans.expect("the remove bit routes");
        assert!(
            !bans.add && bans.remove && !bans.need_reply,
            "the reply bit"
        );

        let send = gate.estate_access_delta(owner, invoice, 192, target);
        let bans = send.bans.expect("both bits route one delta");
        assert!(bans.add && bans.remove, "the pin's order in one payload");

        let send = gate.estate_access_delta(owner, invoice, 256, target);
        assert!(send.bans.is_none(), "the manager bits carry no ban payload");

        // The target read: the handler-less no-module world answers true for
        // everyone (Scene.Permissions.cs 911-924), on the add only.
        let mut gate = sample(false, false, false, false);
        gate.permissions = StaffPermissions::NoModule;
        let send = gate.estate_access_delta(owner, invoice, 64, target);
        assert!(
            send.bans.expect("the add bit routes").target_is_admin,
            "the no-module world refuses every target"
        );
        let send = gate.estate_access_delta(owner, invoice, 128, target);
        assert!(
            !send.bans.expect("the remove bit routes").target_is_admin,
            "the remove branch asks nothing"
        );
    }

    /// The two handler-less modes: with no permissions module registered, or
    /// a bypassed one, the outer gate and the owner-only gate answer true for
    /// everyone (`Scene.Permissions.cs` 867–880, 926–938;
    /// `PermissionsModule.cs` 1550), so a stranger adds and removes. The
    /// owner drop is not a gate — it runs in the handler before the request
    /// queues (816–817) — and still applies.
    #[test]
    fn estate_access_delta_handler_less_modes_admit_anyone() {
        let owner = Uuid::from_u128(1);
        let manager = Uuid::from_u128(2);
        let stranger = Uuid::from_u128(3);
        let added = Uuid::from_u128(10);
        let invoice = Uuid::from_u128(77);
        for mode in [StaffPermissions::NoModule, StaffPermissions::Bypass] {
            let mut gate = sample(false, false, false, false);
            gate.permissions = mode;
            let send = gate.estate_access_delta(stranger, invoice, MANAGER_ADD as i16, added);
            assert_eq!(send.alert, None, "{mode:?} admits the stranger");
            assert_eq!(
                send.managers.expect("the stranger's add answers").managers,
                vec![manager, added]
            );
            let send = gate.estate_access_delta(stranger, invoice, MANAGER_ADD as i16, owner);
            assert_eq!(
                send,
                EstateDeltaSend::default(),
                "{mode:?} still drops the owner"
            );
        }
    }

    /// `CanIssueEstateCommand` with `ownerCommand` true
    /// (`PermissionsModule.cs` 1548-1560, the owner arm at 1556-1557): the
    /// estate owner or an administrator — an estate **manager** no longer
    /// answers, which is the split Q739's bake closes on (a manager passes
    /// the packet's false-flag gate and writes nothing). The two
    /// handler-less modes answer true for anyone, as the manager arm does
    /// (`Scene.Permissions.cs` 867-880), and the administrator arm is the
    /// same rule at the same level boundary.
    #[test]
    fn owner_commands_need_the_owner_or_a_god_not_the_managers() {
        let mut gate = sample(false, false, false, false);
        assert!(
            gate.can_issue_owner_estate_command(Uuid::from_u128(1)),
            "the estate owner"
        );
        assert!(
            !gate.can_issue_owner_estate_command(Uuid::from_u128(2)),
            "an estate manager is not the owner (1556-1557)"
        );
        assert!(
            !gate.can_issue_owner_estate_command(Uuid::from_u128(3)),
            "a stranger is neither"
        );
        // `IsEstateOwner` (EstateSettings.cs 381-384) carries no IsZero
        // guard, so a nil agent answers `owner.Equals(nil)` — false while
        // the estate has an owner. The manager arm's nil refusal above is
        // the pin's at 675-676; this arm has none to mirror.
        assert!(!gate.can_issue_owner_estate_command(Uuid::nil()));
        // No module: the event has no handler, and the default is true.
        gate.permissions = StaffPermissions::NoModule;
        assert!(gate.can_issue_owner_estate_command(Uuid::from_u128(3)));
        assert!(gate.can_issue_owner_estate_command(Uuid::nil()));
        // Bypass: the module returns its value, which defaults to true (82).
        gate.permissions = StaffPermissions::Bypass;
        assert!(gate.can_issue_owner_estate_command(Uuid::from_u128(3)));
        // A grid god is an administrator (617-631 through IsGridAdministrator
        // 641-660) whatever the estate: level 200 and above answers, one
        // below does not — the same boundary the manager arm measures.
        let gate = sample(true, false, false, false);
        gate.note_level(Uuid::from_u128(3), GOD_USER_LEVEL);
        assert!(gate.can_issue_owner_estate_command(Uuid::from_u128(3)));
        gate.note_level(Uuid::from_u128(3), GOD_USER_LEVEL - 1);
        assert!(!gate.can_issue_owner_estate_command(Uuid::from_u128(3)));
        // The manager gate still admits the manager the owner gate refuses:
        // the packet's 11236 gate and the handler's 1551 gate are the two
        // this row runs in that order.
        let gate = sample(false, false, false, false);
        assert!(gate.can_issue_estate_command(Uuid::from_u128(2)));
        assert!(!gate.can_issue_owner_estate_command(Uuid::from_u128(2)));
    }

    #[test]
    fn nil_is_never_staff_and_flags_do_not_enlarge_the_estate() {
        let gate = sample(false, true, true, false);
        assert!(!gate.bypasses(Uuid::nil(), Some(GOD_USER_LEVEL)));
        assert!(gate.bypasses(Uuid::from_u128(1), None));
        assert!(gate.bypasses(Uuid::from_u128(2), None));
        assert!(!gate.bypasses(Uuid::from_u128(3), Some(GOD_USER_LEVEL)));
        assert!(!gate.needs_account_level(Uuid::from_u128(1)));
        assert!(!gate.needs_account_level(Uuid::from_u128(3)));
    }

    #[tokio::test(start_paused = true)]
    async fn an_expiry_sweep_makes_room_without_removing_a_younger_account() {
        let gate = sample(true, false, false, false);
        for n in 1..LEVEL_CACHE {
            gate.note_level(Uuid::from_u128(n as u128), 200);
        }
        tokio::time::advance(Duration::from_secs(100)).await;
        let younger = Uuid::from_u128(1000);
        gate.note_level(younger, 199);
        let new = Uuid::from_u128(1001);
        gate.note_level(new, 200);
        assert_eq!(gate.cached_level(new), None);

        // The first accounts reached their lifetime at the hour mark.
        tokio::time::advance(Duration::from_secs(3501)).await;
        gate.note_level(new, 200);
        assert_eq!(gate.cached_level(new), Some(200));
        assert_eq!(gate.cached_level(Uuid::from_u128(1)), None);
        assert_eq!(gate.cached_level(younger), Some(199));
        tokio::time::advance(Duration::from_secs(200)).await;
        assert_eq!(gate.cached_level(younger), Some(199));
        tokio::time::advance(Duration::from_secs(100)).await;
        assert_eq!(gate.cached_level(younger), None);
    }

    /// Q759 FIX 3: the level a controller holds is the presence's for as long as
    /// it lives, and the account cache's is not.
    ///
    /// `GodController.cs` 53 and 66 store `m_userLevel` once, from
    /// `account.UserLevel` (`ScenePresence.cs` 1209-1213), and nothing moves it
    /// afterwards, while [`Self::god_level`] reads `UserAccountCache`, whose
    /// entry for a local account expires after an hour and which purges on
    /// access rather than on a timer. `GroupsModule.CreateGroup` 985 compares the
    /// stored level with the configured gate, so a resident who was eligible when
    /// they arrived stays eligible for the session after the cache has forgotten
    /// the level. That is what `group_bridge::group_create` reads, off the frame's
    /// `LiveGodFlags` mirror, and this row is the half of that a frame test cannot
    /// reach: `group_bridge.rs`'s tests attach a presence to a bare frame and drive
    /// the gate off the mirror, and a bare frame has no account cache to expire, so
    /// the expiry is witnessed here and the gate's reading of the mirror is
    /// witnessed there.
    #[tokio::test(start_paused = true)]
    async fn the_level_a_controller_holds_outlives_the_account_cache() {
        let gate = sample(true, false, false, false);
        let resident = Uuid::from_u128(7);
        gate.note_level(resident, 5);
        assert_eq!(gate.cached_level(resident), Some(5));
        // The attach chain, `circuit_dispatch.rs` 1098-1099: the level is read
        // once and handed to the controller, which keeps it.
        let controller = gate.god_controller(resident, gate.cached_level(resident));
        assert_eq!(controller.user_level(), 5);

        // An hour and a second: the entry is past its lifetime, and the purge
        // runs on the access below.
        tokio::time::advance(Duration::from_secs(3601)).await;
        assert_eq!(
            gate.cached_level(resident),
            None,
            "the account cache has forgotten the level"
        );
        assert_eq!(
            controller.user_level(),
            5,
            "the controller the presence holds still carries it"
        );
    }

    #[test]
    fn redact_secrets_cover_the_root_and_bypass_limits() {
        let roots = crate::simulation::ROOT_AGENT_LIMIT + ROOT_BYPASS_LIMIT;
        let slots = roots * 2 * 4;
        assert_eq!(
            ferroan_log::MAX_SECRETS,
            slots,
            "log.redact-secrets does not cover {roots} roots with one overlapping login"
        );
    }

    #[test]
    fn an_administrator_is_the_god_rule_and_nil_is_not() {
        let gate = sample(true, false, false, false);
        let god = Uuid::from_u128(4);
        gate.note_level(god, GOD_USER_LEVEL);
        assert!(gate.is_administrator(god));
        assert!(!gate.is_administrator(Uuid::nil()));
        assert!(!gate.is_administrator(Uuid::from_u128(9)));
        let owner_gate = sample(false, true, false, false);
        assert!(owner_gate.is_administrator(Uuid::from_u128(1)));
        assert!(!owner_gate.is_administrator(Uuid::from_u128(2)));
        let manager_gate = sample(false, false, true, false);
        assert!(manager_gate.is_administrator(Uuid::from_u128(2)));
        assert!(!manager_gate.is_administrator(Uuid::from_u128(4)));
    }

    #[test]
    fn a_grid_god_needs_the_flag_and_level_200() {
        let mut gate = sample(true, false, false, false);
        let god = Uuid::from_u128(4);
        assert!(!gate.bypasses(god, Some(199)));
        assert!(gate.bypasses(god, Some(GOD_USER_LEVEL)));
        gate.set_allow_grid_gods(false);
        assert!(!gate.bypasses(god, Some(240)));
        let forced = sample(false, true, true, true);
        assert!(forced.allow_grid_gods);
        assert!(!forced.region_owner_is_god);
        assert!(forced.bypasses(Uuid::from_u128(1), None));
        assert!(forced.bypasses(god, Some(GOD_USER_LEVEL)));
    }

    /// `GodController.CalcRightsGodLevel`: the grid level, then the implicit
    /// estate levels 220 and 210, with the manager check covering the owner.
    #[test]
    fn rights_god_level_follows_the_controllers_implicit_levels() {
        let owner = Uuid::from_u128(1);
        let manager = Uuid::from_u128(2);
        let stranger = Uuid::from_u128(4);
        let grid = sample(true, false, false, false);
        assert_eq!(grid.rights_god_level(stranger, Some(199)), 0);
        assert_eq!(grid.rights_god_level(stranger, Some(GOD_USER_LEVEL)), 200);
        assert_eq!(grid.rights_god_level(stranger, Some(240)), 240);
        assert_eq!(grid.rights_god_level(stranger, None), 0);
        let no_grid = sample(false, false, false, false);
        assert_eq!(no_grid.rights_god_level(stranger, Some(240)), 0);
        // A grid level of 220 or more returns before the estate paths.
        assert_eq!(
            sample(true, true, true, false).rights_god_level(owner, Some(230)),
            230
        );
        // The estate paths need no account level.
        let owner_god = sample(false, true, false, false);
        assert_eq!(owner_god.rights_god_level(owner, None), 220);
        assert_eq!(owner_god.rights_god_level(manager, None), 0);
        let manager_god = sample(false, false, true, false);
        assert_eq!(manager_god.rights_god_level(manager, None), 210);
        // `IsEstateManagerOrOwner`: the owner answers the manager check too.
        assert_eq!(manager_god.rights_god_level(owner, None), 210);
        // `force_grid_gods_only` forces the grid flag on and both estate flags off.
        let forced = sample(true, true, true, true);
        assert_eq!(forced.rights_god_level(owner, None), 0);
        assert_eq!(forced.rights_god_level(stranger, Some(GOD_USER_LEVEL)), 200);
    }

    /// The initial `IsViewerUIGod`: `automatic_gods` without `implicit_gods`
    /// and a rights level of 200 or more. The lookup gate does not need the
    /// permissions module, unlike the admission one.
    #[test]
    fn viewer_ui_god_needs_automatic_gods_without_implicit_gods() {
        let owner = Uuid::from_u128(1);
        let stranger = Uuid::from_u128(4);
        let mut gate = sample(true, false, false, false);
        gate.automatic_gods = true;
        assert!(
            gate.god_controller(stranger, Some(GOD_USER_LEVEL))
                .viewer_ui_god()
        );
        assert!(!gate.god_controller(stranger, Some(199)).viewer_ui_god());
        assert!(!gate.god_controller(stranger, None).viewer_ui_god());
        gate.automatic_gods = false;
        assert!(!gate.god_controller(stranger, Some(240)).viewer_ui_god());
        gate.automatic_gods = true;
        gate.implicit_gods = true;
        assert!(!gate.god_controller(stranger, Some(240)).viewer_ui_god());
        // The estate paths fill the rights level without an account level.
        let owner_gate = sample(false, true, false, false);
        assert!(!owner_gate.god_controller(owner, None).viewer_ui_god());
        let mut auto_owner = owner_gate.clone();
        auto_owner.automatic_gods = true;
        assert!(auto_owner.god_controller(owner, None).viewer_ui_god());
        // The gate is the nil agent only: C# fetches the account for every
        // presence, estate staff included, so the estate owner and manager are
        // looked up too, a region under bypass still looks a grid god up, and
        // a region that allows no grid gods still looks one up, because the
        // freeze's gate reads the level on every region.
        assert!(gate.needs_god_level(stranger));
        assert!(gate.needs_god_level(owner));
        assert!(gate.needs_god_level(Uuid::from_u128(2)));
        assert!(!gate.needs_god_level(Uuid::nil()));
        let mut bypassed = gate.clone();
        bypassed.permissions = StaffPermissions::Bypass;
        assert!(bypassed.needs_god_level(stranger));
        let closed = sample(false, false, false, false);
        assert!(closed.needs_god_level(stranger));
        assert!(
            !closed
                .god_controller(stranger, Some(GOD_USER_LEVEL))
                .viewer_ui_god()
        );
    }

    /// Q912 FIX 7: the account level the attach fetched is the controller's own
    /// `m_userLevel` (`GodController.cs` 53, assigned at 66), it is a separate
    /// number from the rights level beside it, and the one production site that
    /// fills it is [`StaffGate::god_controller`]'s builder. This is the only
    /// test that reads the field back: every other caller in this module reads
    /// `viewer_ui_god` or moves the four levels the toggle moves, and the create
    /// gate's own test seats a controller it builds by hand. So without this the
    /// builder could go and the suite stay green while production refused every
    /// grid god, the field being the one `PermissionsModule.IsGridAdministrator`
    /// reads off a present agent at `PermissionsModule.cs` 650-652 and the one
    /// the frame carries on the viewer's link from there.
    #[test]
    fn the_attach_builds_a_controller_carrying_the_fetched_account_level() {
        let stranger = Uuid::from_u128(4);
        let owner = Uuid::from_u128(1);
        // Neither estate key on, so the stranger's rights level is 0 and the
        // account level is the only number the controller carries.
        let plain = sample(false, false, false, false);
        assert_eq!(
            plain
                .god_controller(stranger, Some(GOD_USER_LEVEL))
                .user_level(),
            GOD_USER_LEVEL
        );
        assert_eq!(plain.god_controller(stranger, Some(199)).user_level(), 199);
        // The field default, which is what an agent whose account the region has
        // not fetched carries, and an account fetched as 0 is the same number.
        assert_eq!(plain.god_controller(stranger, None).user_level(), 0);
        assert_eq!(plain.god_controller(stranger, Some(0)).user_level(), 0);
        // The estate owner's rights level is the implicit constant whatever its
        // account says, and the two fields stay apart: the account in front of
        // the gate is the number the controller carries, and a rights level of
        // 220 neither fills it nor empties it.
        let owner_gate = sample(false, true, false, false);
        assert_eq!(
            owner_gate.rights_god_level(owner, None),
            IMPLICIT_REGION_OWNER
        );
        assert_eq!(
            owner_gate.god_controller(owner, Some(199)).user_level(),
            199
        );
        assert_eq!(owner_gate.god_controller(owner, None).user_level(), 0);
    }

    /// `ScenePresence.IsGod` at the `GodController`'s construction
    /// (`GodController.cs` 128): the rights level at 200 or above with
    /// `implicit_gods` or `automatic_gods` on, and false with both off — the
    /// shipped `[Permissions]` section, so a grid administrator who has not
    /// toggled is no god for the mark (`LandManagementModule.cs` 2398) while
    /// `IsAdministrator` (1731) still admits them. That disagreement is the
    /// whole of the difference between the two handlers' gates.
    #[test]
    fn god_mode_needs_a_mode_key_and_the_rights_level() {
        let owner = Uuid::from_u128(1);
        let manager = Uuid::from_u128(2);
        let stranger = Uuid::from_u128(4);
        // The shipped section: `allow_grid_gods` true and both mode keys false
        // (`fixtures/config/region-shipped/resolved.txt` 517–519).
        let shipped = sample(true, false, false, false);
        shipped.note_level(stranger, GOD_USER_LEVEL);
        assert!(
            shipped.is_administrator(stranger),
            "1731's rule admits a grid god at the level"
        );
        assert!(
            !shipped.is_god_mode(stranger, None),
            "2398's does not, and it reads the same cached level"
        );
        assert!(!shipped.is_god_mode(stranger, Some(GOD_USER_LEVEL)));
        assert!(!shipped.is_god_mode(Uuid::nil(), None));
        // `implicit_gods` alone: the constructor fills `m_godlevel` from the
        // rights level (116–120), so the same agent is a god with no toggle
        // and the rights level is the only test.
        let mut implicit = shipped.clone();
        implicit.implicit_gods = true;
        assert!(implicit.is_god_mode(stranger, None));
        assert!(
            !implicit.is_god_mode(stranger, Some(GOD_USER_LEVEL - 1)),
            "199 is under the level, and an explicit one is the level the pin was built with"
        );
        assert!(!implicit.is_god_mode(Uuid::from_u128(9), None));
        // `automatic_gods` alone fills it too (122–126), and the viewer flag
        // comes with it.
        let mut automatic = shipped.clone();
        automatic.automatic_gods = true;
        assert!(automatic.is_god_mode(stranger, None));
        // The viewer flag takes the level its caller fetched and does not read
        // the cache, so it is spelled out here.
        assert!(
            automatic
                .god_controller(stranger, Some(GOD_USER_LEVEL))
                .viewer_ui_god()
        );
        assert!(!automatic.is_god_mode(stranger, Some(GOD_USER_LEVEL - 1)));
        // Both keys: the constructor's `implicit_gods` branch wins and clears
        // `m_forceGodModeAlwaysOn` (116–120), so the flag is the rights level
        // while the viewer flag stays off.
        let mut both = automatic.clone();
        both.implicit_gods = true;
        assert!(both.is_god_mode(stranger, None));
        assert!(
            !both
                .god_controller(stranger, Some(GOD_USER_LEVEL))
                .viewer_ui_god()
        );
        // The estate paths fill the rights level with no account level: the
        // owner reaches 220 and the manager 210, both over 200, and a stranger
        // reaches neither.
        let estate = sample(true, true, true, false);
        let mut estate_implicit = estate.clone();
        estate_implicit.implicit_gods = true;
        assert!(estate_implicit.is_god_mode(owner, None));
        assert!(estate_implicit.is_god_mode(manager, None));
        assert!(!estate_implicit.is_god_mode(stranger, None));
        assert!(!estate.is_god_mode(owner, None), "neither mode key on");
        // `force_grid_gods_only` turns both estate flags off, so the owner's
        // 220 goes with them and only the grid level is left.
        let mut forced = sample(true, true, true, true);
        forced.implicit_gods = true;
        assert!(!forced.is_god_mode(owner, None));
        forced.note_level(stranger, GOD_USER_LEVEL);
        assert!(forced.is_god_mode(stranger, None));
        // No module: `Permissions.IsEstateManager` finds no handler and
        // answers true for every agent (`Scene.Permissions.cs` 926–938), so
        // `region_manager_is_god` makes a stranger a god at 210 under either
        // mode key.
        let mut handlerless = sample(true, false, true, false);
        handlerless.permissions = StaffPermissions::NoModule;
        assert!(!handlerless.is_god_mode(stranger, None));
        let mut handlerless_implicit = handlerless.clone();
        handlerless_implicit.implicit_gods = true;
        assert!(handlerless_implicit.is_god_mode(stranger, None));
    }

    /// An estate owner or manager who is also a grid god keeps the viewer-god
    /// flag: C# fetches the account for every presence (`ScenePresence.cs`
    /// 1208–1218) and `CalcRightsGodLevel` applies the account level to every
    /// agent (`GodController.cs` 138), so the estate identities never
    /// suppress the account path. The fetch gate must admit estate staff, or
    /// the level never arrives and the flag reads false.
    #[test]
    fn an_estate_staff_grid_god_keeps_the_viewer_god_flag() {
        let owner = Uuid::from_u128(1);
        let manager = Uuid::from_u128(2);
        // The region flags are off: only the account level can fill the
        // rights level, and the gate must admit the fetch for it to arrive.
        let gate = sample(true, false, false, false);
        assert!(gate.needs_god_level(owner));
        assert!(gate.needs_god_level(manager));
        let mut auto = gate.clone();
        auto.automatic_gods = true;
        assert!(
            auto.god_controller(owner, Some(GOD_USER_LEVEL))
                .viewer_ui_god()
        );
        assert!(auto.god_controller(manager, Some(240)).viewer_ui_god());
        assert!(!auto.god_controller(owner, Some(199)).viewer_ui_god());
        assert!(!auto.god_controller(owner, None).viewer_ui_god());
        // implicit_gods still suppresses the viewer flag for everyone.
        let mut implicit = auto.clone();
        implicit.implicit_gods = true;
        assert!(
            !implicit
                .god_controller(owner, Some(GOD_USER_LEVEL))
                .viewer_ui_god()
        );
        // With grid gods off the level is still fetched, for the freeze's gate
        // to read, and the viewer flag still stays off: `rights_god_level`
        // ignores the level when the flag is off.
        let closed = sample(false, false, false, false);
        assert!(closed.needs_god_level(owner));
        assert!(
            !closed
                .god_controller(owner, Some(GOD_USER_LEVEL))
                .viewer_ui_god()
        );
    }

    /// `GodController` reads the god keys itself, with or without the
    /// permissions module (`GodController.cs` 74–112), and with no module
    /// registered `Permissions.IsEstateManager` finds no handler and answers
    /// true for every agent (`Scene.Permissions.cs` 926–938). Under
    /// `NoModule` with `region_manager_is_god` and `automatic_gods`, every
    /// agent is therefore a viewer god and nobody is parcel-hidden, while the
    /// same configuration with the module registered answers through the
    /// handler and keeps a stranger out.
    #[test]
    fn a_region_without_the_module_grants_viewer_gods_like_the_pin() {
        let owner = Uuid::from_u128(1);
        let manager = Uuid::from_u128(2);
        let stranger = Uuid::from_u128(4);
        let mut gate = sample(true, false, true, false);
        gate.permissions = StaffPermissions::NoModule;
        gate.automatic_gods = true;
        // The fetch gate no longer needs the module.
        assert!(gate.needs_god_level(stranger));
        assert!(!gate.needs_god_level(Uuid::nil()));
        // The manager check answers true for every agent: the stranger
        // reaches the implicit estate manager level 210 without an account
        // level.
        assert_eq!(
            gate.rights_god_level(stranger, None),
            IMPLICIT_ESTATE_MANAGER
        );
        assert!(gate.god_controller(stranger, None).viewer_ui_god());
        // A grid level still applies: 240 returns before the manager check,
        // and 200 falls through it to 210 (200 < 210), as `CalcRightsGodLevel`
        // does.
        assert_eq!(gate.rights_god_level(stranger, Some(240)), 240);
        assert!(gate.god_controller(stranger, Some(240)).viewer_ui_god());
        assert_eq!(
            gate.rights_god_level(stranger, Some(GOD_USER_LEVEL)),
            IMPLICIT_ESTATE_MANAGER
        );
        // The estate owner also answers the manager check under NoModule;
        // with `region_owner_is_god` off in this configuration the owner
        // reaches 210 through it, not the 220 owner path (tested below).
        assert_eq!(gate.rights_god_level(owner, None), IMPLICIT_ESTATE_MANAGER);
        assert!(gate.god_controller(owner, None).viewer_ui_god());
        // implicit_gods suppresses the viewer flag as everywhere else.
        let mut implicit = gate.clone();
        implicit.implicit_gods = true;
        assert!(!implicit.god_controller(stranger, None).viewer_ui_god());
        assert!(!implicit.god_controller(stranger, Some(240)).viewer_ui_god());
        // Without automatic_gods there is no viewer god; the rights level is
        // unchanged.
        let mut manual = gate.clone();
        manual.automatic_gods = false;
        assert_eq!(
            manual.rights_god_level(stranger, None),
            IMPLICIT_ESTATE_MANAGER
        );
        assert!(!manual.god_controller(stranger, None).viewer_ui_god());
        // With the estate flag off the stranger has no rights, and the grid
        // path still needs the level.
        let mut estate_off = gate.clone();
        estate_off.region_manager_is_god = false;
        assert_eq!(estate_off.rights_god_level(stranger, None), 0);
        assert!(!estate_off.god_controller(stranger, None).viewer_ui_god());
        assert!(
            estate_off
                .god_controller(stranger, Some(GOD_USER_LEVEL))
                .viewer_ui_god()
        );
        // The owner path alone still grants the owner the viewer god under
        // NoModule.
        let mut owner_god = gate.clone();
        owner_god.region_manager_is_god = false;
        owner_god.region_owner_is_god = true;
        assert_eq!(
            owner_god.rights_god_level(owner, None),
            IMPLICIT_REGION_OWNER
        );
        assert!(owner_god.god_controller(owner, None).viewer_ui_god());
        assert!(!owner_god.god_controller(stranger, None).viewer_ui_god());
        // With the module registered the same configuration answers through
        // the handler: the stranger is not estate staff and stays out, while
        // the manager and the owner stay in.
        let mut enforced = gate.clone();
        enforced.permissions = StaffPermissions::Enforce;
        assert_eq!(enforced.rights_god_level(stranger, None), 0);
        assert!(!enforced.god_controller(stranger, None).viewer_ui_god());
        assert!(enforced.god_controller(manager, None).viewer_ui_god());
        assert!(enforced.god_controller(owner, None).viewer_ui_god());
        // The administrator rule models the module handler, which does not
        // exist under NoModule: the scene's administrator callback reports
        // nobody while admission still admits everybody through `bypasses`.
        assert!(!gate.is_administrator(owner));
        assert!(!gate.is_administrator(stranger));
        assert!(gate.bypasses(stranger, None));
    }

    /// The permissions fixture and its 97 cases, at the revision the pin
    /// stands at. The `IsGod` replay below reads it.
    fn captured_permissions_cases() -> Vec<serde_json::Value> {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/permissions/objects.json"))
                .unwrap();
        assert_eq!(
            fixture["revision"].as_str().unwrap(),
            "7dbaf74dd6d4c520d31875b7e37a31fade29323a"
        );
        let cases = fixture["cases"].as_array().unwrap();
        assert_eq!(cases.len(), 97);
        cases.clone()
    }

    /// One recorded case rebuilt the way the attach path builds its gate: the
    /// six `[Permissions]` keys folded, the estate identities from the case,
    /// and the account level the fetch gate would have asked for. Both
    /// replays share it, so a change to the fold reddens both.
    fn captured_gate(case: &serde_json::Value) -> (StaffGate, Option<i32>, Uuid) {
        let name = case["input"]["name"].as_str().unwrap();
        let input = &case["input"];
        let settings = &case["settings"];
        // Every case registers the module, so the replay runs the
        // handler paths; the NoModule manager check has its own unit
        // test above.
        assert_eq!(
            settings["permissionmodules"].as_str().unwrap(),
            "DefaultPermissionsModule",
            "{name}"
        );
        let (allow, owner_god, manager_god) = fold_god_flags(
            settings["allow_grid_gods"].as_bool().unwrap(),
            settings["region_owner_is_god"].as_bool().unwrap(),
            settings["region_manager_is_god"].as_bool().unwrap(),
            settings["force_grid_gods_only"].as_bool().unwrap(),
        );
        let agent = Uuid::from_u128(1);
        let land_owner = Uuid::from_u128(9);
        let gate = StaffGate {
            identities: Arc::new(Mutex::new(EstateIdentities {
                owner: if input["estateOwner"].as_bool().unwrap() {
                    agent
                } else {
                    land_owner
                },
                managers: if input["manager"].as_bool().unwrap() {
                    vec![agent]
                } else {
                    Vec::new()
                },
            })),
            permissions: if settings["serverside_object_permissions"].as_bool().unwrap() {
                StaffPermissions::Enforce
            } else {
                StaffPermissions::Bypass
            },
            allow_grid_gods: allow,
            region_owner_is_god: owner_god,
            region_manager_is_god: manager_god,
            automatic_gods: settings["automatic_gods"].as_bool().unwrap(),
            implicit_gods: settings["implicit_gods"].as_bool().unwrap(),
            account_uri: String::new(),
            scope_id: Uuid::nil(),
            levels: Arc::new(Mutex::new(LevelCache::default())),
        };
        // The account service answers the case's level for the case's
        // agent when Ferroan asks; C# asks for every presence.
        let level = if gate.needs_god_level(agent) {
            Some(i32::try_from(input["userLevel"].as_i64().unwrap()).unwrap())
        } else {
            None
        };
        (gate, level, agent)
    }

    /// The oracle records `IsViewerUIGod` from the pinned `GodController`
    /// built at the real presence construction (`ScenePresence.cs`
    /// 1208–1218). Ferroan must reach the same flag through the same two
    /// steps the attach path takes: the fetch gate decides whether the
    /// account level is asked for, and the rights fold decides the flag.
    /// Every permissions case replays here, so a gate that skips estate
    /// staff, a fold that drops the account level or a missing
    /// `automatic_gods` check fails on the recorded value.
    #[test]
    fn captured_viewer_god_matches_the_permissions_oracle() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/permissions/objects.json"))
                .unwrap();
        assert_eq!(
            fixture["revision"].as_str().unwrap(),
            "7dbaf74dd6d4c520d31875b7e37a31fade29323a"
        );
        let cases = fixture["cases"].as_array().unwrap();
        assert_eq!(cases.len(), 97);
        let agent = Uuid::from_u128(1);
        let land_owner = Uuid::from_u128(9);
        for case in cases {
            let name = case["input"]["name"].as_str().unwrap();
            let input = &case["input"];
            let settings = &case["settings"];
            // Every case registers the module, so the replay runs the
            // handler paths; the NoModule manager check has its own unit
            // test above.
            assert_eq!(
                settings["permissionmodules"].as_str().unwrap(),
                "DefaultPermissionsModule",
                "{name}"
            );
            let (allow, owner_god, manager_god) = fold_god_flags(
                settings["allow_grid_gods"].as_bool().unwrap(),
                settings["region_owner_is_god"].as_bool().unwrap(),
                settings["region_manager_is_god"].as_bool().unwrap(),
                settings["force_grid_gods_only"].as_bool().unwrap(),
            );
            let gate = StaffGate {
                identities: Arc::new(Mutex::new(EstateIdentities {
                    owner: if input["estateOwner"].as_bool().unwrap() {
                        agent
                    } else {
                        land_owner
                    },
                    managers: if input["manager"].as_bool().unwrap() {
                        vec![agent]
                    } else {
                        Vec::new()
                    },
                })),
                permissions: if settings["serverside_object_permissions"].as_bool().unwrap() {
                    StaffPermissions::Enforce
                } else {
                    StaffPermissions::Bypass
                },
                allow_grid_gods: allow,
                region_owner_is_god: owner_god,
                region_manager_is_god: manager_god,
                automatic_gods: settings["automatic_gods"].as_bool().unwrap(),
                implicit_gods: settings["implicit_gods"].as_bool().unwrap(),
                account_uri: String::new(),
                scope_id: Uuid::nil(),
                levels: Arc::new(Mutex::new(LevelCache::default())),
            };
            // The account service answers the case's level for the case's
            // agent when Ferroan asks; C# asks for every presence.
            let level = if gate.needs_god_level(agent) {
                Some(i32::try_from(input["userLevel"].as_i64().unwrap()).unwrap())
            } else {
                None
            };
            assert_eq!(
                gate.god_controller(agent, level).viewer_ui_god(),
                case["expected"]["isViewerUIGod"].as_bool().unwrap(),
                "{name}: viewer UI god"
            );
        }
    }

    /// The recording's other flag, `IsGod`, which the god mark reads
    /// (`LandManagementModule.cs` 2398) and the force owner does not (1731
    /// reads `Permissions.IsGod`). The same 97 cases carry the disagreement
    /// the mark's gate turns on: `grid-god-mode-off` is a grid administrator
    /// at level 200 on the shipped `[Permissions]` section and is recorded
    /// false, against `grid-god-mode-on` and `grid-god-implicit` at the same
    /// level recorded true, and the estate paths, level 199 below the
    /// threshold and `allow_grid_gods` off at level 240 either side. The
    /// pinned value comes from the real `GodController` the presence
    /// construction builds, before any viewer toggle, which is the half
    /// [`StaffGate::is_god_mode`] models.
    #[test]
    fn captured_is_god_matches_the_permissions_oracle() {
        let cases = captured_permissions_cases();
        let mut answered = [0; 2];
        for case in &cases {
            let name = case["input"]["name"].as_str().unwrap();
            let (gate, level, agent) = captured_gate(case);
            let recorded = case["expected"]["isGod"].as_bool().unwrap();
            answered[usize::from(recorded)] += 1;
            assert_eq!(gate.is_god_mode(agent, level), recorded, "{name}: IsGod");
        }
        // A recording where every case answered the same would compare
        // nothing, so both answers have to be in it.
        assert!(
            answered[0] >= 5 && answered[1] >= 5,
            "the recording covers both answers: {} no, {} yes",
            answered[0],
            answered[1]
        );
        // The case the mark's gate turns on, by name: a grid administrator at
        // level 200 on the shipped section, recorded false.
        let case_named = |wanted: &str| {
            cases
                .iter()
                .find(|case| case["input"]["name"].as_str() == Some(wanted))
                .unwrap_or_else(|| panic!("the fixture carries {wanted}"))
        };
        let shipped = case_named("grid-god-mode-off");
        assert!(
            !shipped["expected"]["isGod"].as_bool().unwrap(),
            "a grid administrator on the shipped section is no god for 2398"
        );
        // And the case that tells the two flags apart: under `implicit_gods`
        // the same level is a god and not a viewer god, so a mark gate that
        // read `IsViewerUIGod` answers differently here.
        let implicit = case_named("grid-god-implicit");
        assert!(implicit["expected"]["isGod"].as_bool().unwrap());
        assert!(
            !implicit["expected"]["isViewerUIGod"].as_bool().unwrap(),
            "the two flags differ in the recording"
        );
        // And the same case against the rule 1731 reads, which is what this
        // item shipped before the review: the administrator rule admits a grid
        // god at the level, so that rule resets the parcel where the pin
        // alerts. `grid-god-mode-off` is the case that tells the two rules
        // apart, and the assertion is on the recorded flag above. Both rules
        // are called the way the region calls them — no level argument, the
        // level out of the cache the attach path's fetch filled — which is
        // why the level is noted here first.
        let (gate, level, agent) = captured_gate(shipped);
        let level = level.expect("the shipped-section case fetches a level");
        gate.note_level(agent, level);
        assert!(
            gate.is_administrator(agent),
            "1731's rule admits the shipped-section grid god"
        );
        assert!(
            !gate.is_god_mode(agent, None),
            "and 2398's refuses them, which is the fix"
        );
    }

    /// Q858's toggle, replayed on the same 97 cases and the same gate both
    /// replays above share. The oracle runs three steps on one root presence
    /// after every permission probe and records what `SendAdminResponse`
    /// carried and the presence's two flags after each: the arrival's
    /// `GodController.SyncViewerState` (200-211), which
    /// `ScenePresence.CompleteMovement` makes at 2478, then the viewer's own
    /// `RequestGodlikePowers` through the pinned
    /// `ScenePresence.GrantGodlikePowers` (5122) as `RequestGodMode`
    /// (213-222), on and then off. Ferroan reaches the same answers through
    /// [`StaffGate::god_controller`], which is the constructor the two flags
    /// above already replay, and through
    /// [`ferroan_scene::GodController::sync_viewer_state`] and
    /// [`ferroan_scene::GodController::request_god_mode`].
    ///
    /// The three steps are what tell the settings apart, and the recording
    /// carries all of them: with neither key both levels move together, the
    /// arrival is silent and the viewer is a god on and not off; under
    /// `automatic_gods` the constructor has already filled both levels, so the
    /// arrival answers the rights level and the request that follows is silent
    /// against 215's guard; under `implicit_gods` the arrival stays silent, the
    /// off step answers zero and leaves `IsGod` at the rights level, so the two
    /// flags disagree; and a viewer whose rights level is under 200 answers
    /// nothing at all, which is `UpdateGodLevels`' first branch (162-170)
    /// meeting `RequestGodMode`'s guard at 215. A level the pin truncates on
    /// the wire is recorded whole here and narrowed by the circuit, as
    /// `LLClientView.cs` 3520 does.
    #[test]
    fn captured_god_toggle_matches_the_permissions_oracle() {
        let cases = captured_permissions_cases();
        let nil = uuid::Uuid::nil().to_string();
        let mut moved = 0;
        let mut silent = 0;
        let mut implicit_disagreement = 0;
        let mut arrival_answers = 0;
        let mut arrival_then_silent = 0;
        for case in &cases {
            let name = case["input"]["name"].as_str().unwrap();
            let (gate, level, agent) = captured_gate(case);
            let mut god = gate.god_controller(agent, level);
            let recorded = &case["expected"]["god"];
            let mut arrival_answered = false;
            // The three steps in the pin's order. `SyncViewerState` takes no
            // argument but the child-agent flag its own guard reads (207), and
            // the fixture clears that flag as `MakeRootAgent` does (1484), so
            // `false` is the shape recorded; the two toggles are the viewer's
            // own request.
            let steps: [(&str, Option<bool>); 3] =
                [("arrival", None), ("on", Some(true)), ("off", Some(false))];
            for (step, godlike) in steps {
                let want = &recorded[step];
                let answers = want["sent"].as_array().unwrap();
                let answered = match godlike {
                    None => god.sync_viewer_state(false),
                    Some(godlike) => god.request_god_mode(godlike),
                };
                let expected: Vec<serde_json::Value> = match answered {
                    // Both senders send one answer and only when the level
                    // moved; `SendAdminResponse`'s token is the zero UUID both
                    // of them pass (210, 219).
                    Some(level) => vec![serde_json::json!({
                        "token": nil,
                        "level": level,
                    })],
                    None => Vec::new(),
                };
                let sent: Vec<&serde_json::Value> = answers.iter().collect();
                assert_eq!(
                    sent,
                    expected.iter().collect::<Vec<_>>(),
                    "{name}: {step} answers"
                );
                assert_eq!(
                    want["isGod"].as_bool().unwrap(),
                    god.is_god(),
                    "{name}: {step} IsGod"
                );
                assert_eq!(
                    want["isViewerUIGod"].as_bool().unwrap(),
                    god.viewer_ui_god(),
                    "{name}: {step} IsViewerUIGod"
                );
                if step == "arrival" {
                    arrival_answered = answered.is_some();
                    if arrival_answered {
                        arrival_answers += 1;
                    }
                } else if step == "on" {
                    if answered.is_some() {
                        moved += 1;
                    } else {
                        silent += 1;
                        // The shape the arrival step exists for: the level was
                        // answered on arrival and the first request is then
                        // silent, because 217's guard compares against the
                        // level the viewer was already told. A port that never
                        // syncs at arrival answers that same level on "on"
                        // instead, and the two shapes answer the same level
                        // somewhere in the three steps — this pair of counters
                        // is what tells them apart.
                        if arrival_answered {
                            arrival_then_silent += 1;
                        }
                    }
                }
                if step == "off" && god.is_god() && !god.viewer_ui_god() {
                    implicit_disagreement += 1;
                }
            }
        }
        // A recording where every case answered the same would compare
        // nothing, so all three shapes have to be in it.
        assert!(
            moved >= 5,
            "the recording carries {moved} toggles that answer"
        );
        assert!(
            silent >= 5,
            "and {silent} that are refused, which is the other half"
        );
        assert!(
            implicit_disagreement >= 1,
            "and at least one case where the off step leaves IsGod true, which \
             is the implicit_gods disagreement the two flags carry"
        );
        assert!(
            arrival_answers >= 5,
            "and {arrival_answers} cases whose arrival answers a level, which \
             is `automatic_gods` meeting `SyncViewerState`"
        );
        assert!(
            arrival_then_silent >= 5,
            "and {arrival_then_silent} cases where the arrival answers and the \
             first request is silent, which is the shape a port that never \
             syncs at arrival cannot produce"
        );
        // The case the two shapes turn on, by name: the shipped
        // `[Permissions]` section answers the rights level on and zero off,
        // and `grid-gods-disabled` — the same account level with
        // `allow_grid_gods` off — answers nothing at all.
        let case_named = |wanted: &str| {
            cases
                .iter()
                .find(|case| case["input"]["name"].as_str() == Some(wanted))
                .unwrap_or_else(|| panic!("the fixture carries {wanted}"))
        };
        let shipped = case_named("grid-god-mode-off");
        assert_eq!(
            shipped["expected"]["god"]["on"]["sent"][0]["level"]
                .as_i64()
                .unwrap(),
            i64::from(ferroan_scene::god_mode::GOD_LEVEL)
        );
        // The off step answers, because the viewer started below the level it
        // was just told: 215's guard compares against `m_lastLevelToViewer`,
        // which the on step moved to the rights level.
        assert_eq!(
            shipped["expected"]["god"]["off"]["sent"][0]["level"]
                .as_i64()
                .unwrap(),
            0
        );
        assert!(
            !shipped["expected"]["god"]["off"]["isGod"]
                .as_bool()
                .unwrap(),
            "and both flags come down with it"
        );
        assert!(
            !shipped["expected"]["god"]["off"]["isViewerUIGod"]
                .as_bool()
                .unwrap()
        );
        // The case the arrival step was added for, and the one the review
        // found wrong: `grid-god-mode-on` carries `automatic_gods`, so the
        // constructor fills `m_viewergodlevel` at the rights level and the
        // arrival's `SyncViewerState` answers it (202-210). The request that
        // follows then finds 215's guard already closed and answers nothing,
        // which is the opposite of what a recording that starts at the toggle
        // says.
        let automatic = case_named("grid-god-mode-on");
        assert_eq!(
            automatic["expected"]["god"]["arrival"]["sent"][0]["level"]
                .as_i64()
                .unwrap(),
            i64::from(ferroan_scene::god_mode::GOD_LEVEL)
        );
        assert!(
            automatic["expected"]["god"]["on"]["sent"]
                .as_array()
                .unwrap()
                .is_empty(),
            "and the request after the arrival is silent"
        );
        assert_eq!(
            automatic["expected"]["god"]["off"]["sent"][0]["level"]
                .as_i64()
                .unwrap(),
            0
        );
        let disabled = case_named("grid-gods-disabled");
        assert!(
            disabled["expected"]["god"]["on"]["sent"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert!(
            disabled["expected"]["god"]["off"]["sent"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        // And `implicit_gods` at the same level: the off step answers zero
        // and leaves the god flag up, which is the disagreement above.
        let implicit = case_named("grid-god-implicit");
        assert_eq!(
            implicit["expected"]["god"]["off"]["sent"][0]["level"]
                .as_i64()
                .unwrap(),
            0
        );
        assert!(
            implicit["expected"]["god"]["off"]["isGod"]
                .as_bool()
                .unwrap()
        );
        assert!(
            !implicit["expected"]["god"]["off"]["isViewerUIGod"]
                .as_bool()
                .unwrap()
        );
    }

    /// A gate in one of the three permissions worlds the experience rows name,
    /// with [`sample`]'s owner and estate manager so the recheck's second half
    /// has someone to admit.
    fn experience_gate(permissions: StaffPermissions) -> StaffGate {
        let mut gate = sample(false, false, false, false);
        gate.permissions = permissions;
        gate
    }

    /// The `estateexperiencedelta` gate (Q720) on its own bits: the six arms
    /// route in the pin's worker's order, each one carrying both of its list's
    /// bits, and nothing else routes. The recording's `experience` rows replay
    /// below; these are the cases no row names — the two fan-out bits and 1024
    /// alone, the manager standing the recheck reads in each world, and the
    /// fan-out facts' shape.
    #[test]
    fn estate_experience_delta_routes_each_pair_on_its_own_bits() {
        let owner = Uuid::from_u128(1);
        let invoice = Uuid::from_u128(77);
        let experience = Uuid::from_u128(10);
        let gate = experience_gate(StaffPermissions::Enforce);

        // The six pairs, in the worker's own order: 4 and 8 the key list
        // (1407, 1440), 16 and 32 the allowed list (1460, 1493), 64 and 128 the
        // blocked list (1516, 1549). One bit of a pair routes that list's
        // payload with the other flag false; both bits route one payload with
        // both true, because the branch reads the two bits once and not twice.
        for (bit, list) in [
            (EXPERIENCE_KEY_ADD, 0usize),
            (EXPERIENCE_KEY_REMOVE, 0),
            (EXPERIENCE_ALLOWED_ADD, 1),
            (EXPERIENCE_ALLOWED_REMOVE, 1),
            (EXPERIENCE_BLOCKED_ADD, 2),
            (EXPERIENCE_BLOCKED_REMOVE, 2),
        ] {
            let (add_bit, remove_bit) = match list {
                0 => (EXPERIENCE_KEY_ADD, EXPERIENCE_KEY_REMOVE),
                1 => (EXPERIENCE_ALLOWED_ADD, EXPERIENCE_ALLOWED_REMOVE),
                _ => (EXPERIENCE_BLOCKED_ADD, EXPERIENCE_BLOCKED_REMOVE),
            };
            let send = gate.estate_experience_delta(owner, invoice, bit as i16, experience);
            let routed = [&send.key, &send.allowed, &send.blocked];
            let payloads = routed.iter().filter(|payload| payload.is_some()).count();
            assert_eq!(payloads, 1, "{bit} routes {payloads} lists");
            for (index, payload) in routed.iter().enumerate() {
                match payload {
                    None => assert_ne!(index, list, "{bit} routes no {index} list"),
                    Some(payload) => {
                        assert_eq!(index, list, "{bit} routes list {index}");
                        assert_eq!(payload.invoice, invoice, "{bit}");
                        assert_eq!(payload.target, experience, "{bit}");
                        assert_eq!(payload.add, bit & add_bit != 0, "{bit}: the add flag");
                        assert_eq!(
                            payload.remove,
                            bit & remove_bit != 0,
                            "{bit}: the remove flag"
                        );
                        assert!(payload.need_reply, "{bit}: 1024 is clear");
                    }
                }
            }
            assert_eq!(send.alert, None, "{bit}");
            assert_eq!(send.fan_out, None, "{bit}");
        }

        // Both bits of one pair: one payload, both flags set.
        let send = gate.estate_experience_delta(owner, invoice, 12, experience);
        let key = send.key.as_ref().expect("12 routes the key list");
        assert!(key.add && key.remove, "12 sets both key flags");
        assert!(
            send.allowed.is_none() && send.blocked.is_none(),
            "12 routes one list"
        );

        // Both bits of three pairs at once: all three, each on its own list.
        let send = gate.estate_experience_delta(owner, invoice, 252, experience);
        assert!(send.key.is_some() && send.allowed.is_some() && send.blocked.is_some());
    }

    /// The bits that route nothing (Q720): the two fan-out bits and 1024 alone,
    /// or nothing at all. The pin runs no branch on them either, so both sides
    /// answer with nothing and there is no divergence to record — the same rule
    /// the access delta's own test states. Beside a routed bit the fan-out bits
    /// do their work, which the test below and the rows below cover.
    #[test]
    fn estate_experience_delta_other_bits_do_nothing() {
        let owner = Uuid::from_u128(1);
        let invoice = Uuid::from_u128(77);
        let experience = Uuid::from_u128(10);
        for permissions in [
            StaffPermissions::Enforce,
            StaffPermissions::Bypass,
            StaffPermissions::NoModule,
        ] {
            let gate = experience_gate(permissions);
            for bits in [0i32, 1, 2, 3, 1024, 1027] {
                let send = gate.estate_experience_delta(owner, invoice, bits as i16, experience);
                assert_eq!(
                    send,
                    EstateExperienceDeltaSend::default(),
                    "{permissions:?} routes bits {bits}"
                );
            }
        }
    }

    /// The recheck (1376-1382) in each of the three worlds. In enforcement the
    /// outer gate (11157) already refuses a stranger, so the recheck cannot fail
    /// where it is reached; with no module registered both module events have no
    /// handler and answer true for everyone, nil included; and in the bypass
    /// world the nil actor alone fails it, because both nil checks (617-619,
    /// 674-676) come before `IsGridAdministrator`'s bypass return (640-643). The
    /// alert is the pin's own string at 931/1380 and nothing is routed, which is
    /// what the recorded `experience bypass nil-actor-adds-key` row compares
    /// below.
    #[test]
    fn estate_experience_delta_alerts_only_where_the_recheck_refuses() {
        let owner = Uuid::from_u128(1);
        let manager = Uuid::from_u128(2);
        let stranger = Uuid::from_u128(3);
        let invoice = Uuid::from_u128(77);
        let experience = Uuid::from_u128(10);

        // Enforcement: the outer gate refuses the stranger silently, and admits
        // the owner and the estate manager with no alert.
        let gate = experience_gate(StaffPermissions::Enforce);
        assert_eq!(
            gate.estate_experience_delta(stranger, invoice, 4, experience),
            EstateExperienceDeltaSend::default(),
            "a stranger's delta is the pin's silent return"
        );
        for agent in [owner, manager] {
            let send = gate.estate_experience_delta(agent, invoice, 4, experience);
            assert_eq!(send.alert, None, "{agent} passes the recheck");
            assert!(send.key.is_some(), "{agent} routes the key list");
        }

        // No module: both events have no handler and answer true for everyone,
        // so even the nil actor routes and draws no alert.
        let gate = experience_gate(StaffPermissions::NoModule);
        let send = gate.estate_experience_delta(Uuid::nil(), invoice, 4, experience);
        assert_eq!(send.alert, None, "no module answers true for nil");
        assert!(send.key.is_some(), "the nil actor's delta routes");

        // Bypass: the outer gate answers true for nil, the recheck refuses it,
        // and the alert stands in place of every payload.
        let gate = experience_gate(StaffPermissions::Bypass);
        let send = gate.estate_experience_delta(Uuid::nil(), invoice, 4, experience);
        assert_eq!(send.alert.as_deref(), Some(PERMISSIONS_ALERT));
        assert!(
            send.key.is_none() && send.allowed.is_none() && send.blocked.is_none(),
            "the refusal routes nothing"
        );
        assert_eq!(send.fan_out, None, "the refusal carries no fan-out facts");
        let send = gate.estate_experience_delta(owner, invoice, 4, experience);
        assert_eq!(send.alert, None, "a real agent passes the bypass recheck");
        assert!(send.key.is_some());
    }

    /// The fan-out facts (1369, 1384-1405): present when either `doOtherEstates`
    /// bit is set, carrying the requester, the **experience** the delta names
    /// (1364 - not a user's id), the administrator read the pin takes of the
    /// requester at 1376, and both manager flags false, this worker having no
    /// manager arms to set them.
    #[test]
    fn estate_experience_delta_carries_the_fan_out_facts_only_with_a_modifier_bit() {
        let owner = Uuid::from_u128(1);
        let invoice = Uuid::from_u128(77);
        let experience = Uuid::from_u128(10);

        // Enforcement: the owner is not an administrator on this fixture, so the
        // pin's `isadmin` is false and the walk's per-estate filter (1398) reads
        // the estate's own standing.
        let gate = experience_gate(StaffPermissions::Enforce);
        let send = gate.estate_experience_delta(owner, invoice, 5, experience);
        let facts = send.fan_out.expect("bit 1 attaches the facts");
        assert_eq!(facts.agent, owner);
        assert_eq!(facts.target, experience, "the experience, not a user");
        assert!(!facts.is_admin, "the owner is no administrator here");
        assert!(!facts.manager_add && !facts.manager_remove);
        assert!(send.key.is_some(), "the routed bit still routes");

        // Bit 2 alone rides the same test at 1369.
        let send = gate.estate_experience_delta(owner, invoice, 2 | 4, experience);
        assert!(send.fan_out.is_some(), "bit 2 is a doOtherEstates bit");

        // The bypass and no-module worlds answer the administrator read true for
        // every real agent, which is what the walk's filter short-circuits on.
        for permissions in [StaffPermissions::Bypass, StaffPermissions::NoModule] {
            let gate = experience_gate(permissions);
            let send = gate.estate_experience_delta(owner, invoice, 1 | 4, experience);
            assert!(
                send.fan_out
                    .expect("the fan-out bits attach the facts")
                    .is_admin,
                "{permissions:?} answers the administrator read true"
            );
        }
    }

    /// The pin's own delta, gate, ban and allow rows replay through the staff
    /// gate. [fixtures/estate-delta](../../../fixtures/estate-delta/README.md)
    /// records the manager delta rows — three permission worlds against
    /// fifteen actor and bit sets, each run through the pinned
    /// `EstateManagementModule`'s handler, worker and idle flush — the gate
    /// rows from the pinned `Scene.Permissions` calls at the delta's two
    /// doors (Q617), the ban rows: twenty-one cases in the three worlds, the
    /// god world's two administrator-target rows and the presence rows' four,
    /// each run through the pinned module's ban add (1067-1157) and remove
    /// (1159-1200) branches (Q618), and the allow rows: twenty-two cases in
    /// those three worlds plus the grid-god world's six, each run through the
    /// pinned module's allow add (960-993) and remove (995-1013) branches
    /// (Q619). Every row compares here, so a gate that skips a door, a list
    /// that moves differently, an alert the pin does not send, a routed delta
    /// that carries the wrong bits, a store the flush would not write fails
    /// the recording. Two rows do not compare — `delta bypass nil-adds` and
    /// the two `access bypass nil-actor-*` rows, where the pin's worker
    /// recheck (927-933) refuses nil and Ferroan's bypass commits; the test
    /// asserts the divergence [docs/found/Q617.md](../../../docs/found/Q617.md)
    /// records instead of the match, and
    /// [docs/found/Q619.md](../../../docs/found/Q619.md) carries the allow
    /// bits' two. The ban and allow rows' commits, lists and send-home legs
    /// replay on the frame side
    /// (`crates/ferroan-scene/src/frame/tests/estate_bans.rs` and
    /// `estate_access.rs`); the gate compares the routing, the permissions
    /// read and the owner-only interaction here.
    #[test]
    fn the_recorded_delta_rows_replay_through_the_staff_gate() {
        assert_eq!(
            include_str!("../../../fixtures/estate-delta/revision.txt").trim(),
            "7dbaf74dd6d4c520d31875b7e37a31fade29323a"
        );
        let text = include_str!("../../../fixtures/estate-delta/cases.txt");

        fn id(text: &str) -> Uuid {
            Uuid::parse_str(text).unwrap()
        }
        fn fixture_gate(
            permissions: StaffPermissions,
            owner: Uuid,
            managers: Vec<Uuid>,
        ) -> StaffGate {
            StaffGate {
                identities: Arc::new(Mutex::new(EstateIdentities { owner, managers })),
                permissions,
                allow_grid_gods: false,
                region_owner_is_god: false,
                region_manager_is_god: false,
                automatic_gods: false,
                implicit_gods: false,
                account_uri: String::new(),
                scope_id: Uuid::nil(),
                levels: Arc::new(Mutex::new(LevelCache::default())),
            }
        }
        /// The fixture's fourth world (Q618): enforcement with
        /// `region_manager_is_god` turned on (`PermissionsModule.cs`
        /// 164-165), the one key that makes the estate manager an
        /// administrator — the ban add's target read answers it through
        /// [`StaffGate::is_administrator_snapshot`]'s manager arm.
        fn fixture_god_gate(owner: Uuid, managers: Vec<Uuid>) -> StaffGate {
            StaffGate {
                region_manager_is_god: true,
                ..fixture_gate(StaffPermissions::Enforce, owner, managers)
            }
        }
        /// The fixture's sixth world (Q619): enforcement with
        /// `allow_grid_gods` on and the one account the oracle's stub answers
        /// a level for (`PermissionsModule.cs` 654-656 reads the level the
        /// account service returned). The two region-god keys stay at their
        /// defaults, so the owner and the estate manager reach the outer gate
        /// through [`StaffGate::is_estate_staff`] and the grid god through
        /// [`StaffGate::is_administrator_snapshot`]'s grid-god arm — the two
        /// routes the rows below tell apart.
        fn fixture_grid_god_gate(owner: Uuid, managers: Vec<Uuid>) -> StaffGate {
            let mut gate = fixture_gate(StaffPermissions::Enforce, owner, managers);
            gate.set_allow_grid_gods(true);
            gate.note_level(id("00000000-0000-0000-0000-000000000034"), GOD_USER_LEVEL);
            gate
        }
        let owner = id("00000000-0000-0000-0000-00000000002a");
        let manager = id("00000000-0000-0000-0000-00000000002b");
        let stranger = id("00000000-0000-0000-0000-00000000002c");
        let added = id("00000000-0000-0000-0000-00000000002d");
        let invoice = id("00000000-0000-0000-0000-000000000077");
        let seeded = |index: usize| id(&format!("00000000-0000-0000-0000-{:012x}", 0x100 + index));
        let actor = |name: &str| match name {
            "owner" => owner,
            "manager" => manager,
            "stranger" => stranger,
            "nil" => Uuid::nil(),
            // The grid-god world's actor (Q619), the one id the oracle's
            // account stub answers a level for.
            "gridgod" => id("00000000-0000-0000-0000-000000000034"),
            other => panic!("the row names no actor {other}"),
        };
        let target = |name: &str| match name {
            "added" => added,
            "manager" => manager,
            "zero" => Uuid::nil(),
            "owner" => owner,
            "stranger" => stranger,
            // The presence rows' targets (Q618), the ids the fixture's role
            // table names.
            "target-a" => id("00000000-0000-0000-0000-000000000030"),
            "target-b" => id("00000000-0000-0000-0000-000000000031"),
            "target-c" => id("00000000-0000-0000-0000-000000000032"),
            "target-d" => id("00000000-0000-0000-0000-000000000033"),
            // The allow rows' seeded-next target (Q619): the id past the end
            // of the 0x400 run the `seed_access=499` rows seed, so the row
            // that commits the 500th entry adds an id the base/count form of
            // the recorded list names.
            "seeded-next" => id("00000000-0000-0000-0000-0000000005f3"),
            // The group rows' two seeded targets (Q620): the word past the end
            // of the 0x600 run the `seed_groups=62` rows seed, so the row that
            // commits the 63rd entry adds an id the base/count form of the
            // recorded list names, and the run's first id, which the remove at
            // the cap takes and leaves the still-uniform 62-id run
            // `AccessListText` names from the second.
            "seeded-group-next" => id("00000000-0000-0000-0000-00000000063e"),
            "seeded-group-first" => id("00000000-0000-0000-0000-000000000600"),
            other => panic!("the row names no target {other}"),
        };
        let mode = |world: &str| match world {
            "enforce" => StaffPermissions::Enforce,
            "bypass" => StaffPermissions::Bypass,
            "nomodule" => StaffPermissions::NoModule,
            other => panic!("the row names no world {other}"),
        };
        // A bracketed field of a recorded result — `alerts=[…]`,
        // `lists=[…]`, `stored=[…]` — split on the pin's `|` separator;
        // empty brackets record the empty list.
        let bracketed = |result: &str, key: &str| -> Vec<String> {
            let marker = format!("{key}=[");
            let start = result
                .find(&marker)
                .unwrap_or_else(|| panic!("the result carries no {key}: {result}"))
                + marker.len();
            let end = start + result[start..].find(']').unwrap();
            let body = &result[start..end];
            if body.is_empty() {
                Vec::new()
            } else {
                body.split('|').map(str::to_owned).collect()
            }
        };
        let ids = |joined: &str| -> Vec<Uuid> {
            if joined.is_empty() {
                Vec::new()
            } else {
                joined.split(',').map(id).collect()
            }
        };
        let joined = |list: &[Uuid]| -> String {
            list.iter()
                .map(Uuid::to_string)
                .collect::<Vec<_>>()
                .join(",")
        };

        let mut delta_rows = 0;
        let mut gate_rows = 0;
        let mut ban_rows = 0;
        let mut access_rows = 0;
        let mut access_dropped = 0;
        let mut access_diverged = 0;
        let mut group_rows = 0;
        let mut group_dropped = 0;
        let mut group_diverged = 0;
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("gate ") {
                let fields: Vec<&str> = rest.split(' ').collect();
                assert_eq!(fields.len(), 5, "{line}");
                assert_eq!(fields[3], "->", "{line}");
                let gate = fixture_gate(mode(fields[0]), owner, vec![manager]);
                let agent = actor(fields[1]);
                let answered = if fields[2] == "outer" {
                    gate.can_issue_estate_command(agent)
                } else {
                    assert_eq!(fields[2], "owner-only", "{line}");
                    let identities = gate.lock_identities();
                    gate.owner_gate(agent, &identities)
                };
                assert_eq!(answered, fields[4] == "True", "{line}");
                gate_rows += 1;
                continue;
            }
            if let Some(rest) = line.strip_prefix("delta ") {
                delta_rows += 1;
                let (head, result) = rest
                    .split_once(" -> ")
                    .unwrap_or_else(|| panic!("{line} carries no result"));
                let fields: Vec<&str> = head.split(' ').collect();
                assert_eq!(fields.len(), 6, "{line}");
                let world = mode(fields[0]);
                let case = fields[1];
                let named = |prefix: &str| -> &str {
                    fields
                        .iter()
                        .copied()
                        .find_map(|field| field.strip_prefix(prefix))
                        .unwrap_or_else(|| panic!("{line} names no {prefix}"))
                };
                let bits: i16 = named("bits=").parse().unwrap();
                let seed: usize = named("seed=").parse().unwrap();
                let seed_list: Vec<Uuid> = std::iter::once(manager)
                    .chain((0..seed).map(seeded))
                    .collect();
                let gate = fixture_gate(world, owner, seed_list.clone());
                let send = gate.estate_access_delta(
                    actor(named("actor=")),
                    invoice,
                    bits,
                    target(named("user=")),
                );
                if result == "gate=false" {
                    // The outer gate refused: the handler never ran, the
                    // list never moved.
                    assert_eq!(send, EstateDeltaSend::default(), "{line}");
                    assert_eq!(gate.managers(), seed_list, "{line}");
                    continue;
                }
                if world == StaffPermissions::Bypass && case == "nil-adds" {
                    // The recorded divergence: the pin's worker recheck
                    // refuses nil — IsAdministrator and IsEstateManager
                    // each reject the zero id before any bypass answer
                    // (617–619, 674–676) — while Ferroan's bypass answers
                    // true at both doors and commits the add. The row must
                    // still be the pin's refusal; a recording that moved
                    // makes this branch wrong, not the gate.
                    assert_eq!(
                        bracketed(result, "alerts"),
                        vec![PERMISSIONS_ALERT.to_owned()],
                        "{line}"
                    );
                    assert!(bracketed(result, "lists").is_empty(), "{line}");
                    assert!(send.alert.is_none(), "{line}");
                    let reply = send.managers.expect("the bypass commits the add");
                    assert_eq!(reply.invoice, invoice, "{line}");
                    assert_eq!(reply.managers, vec![manager, added], "{line}");
                    assert_eq!(gate.managers(), vec![manager, added], "{line}");
                    continue;
                }
                // The alert: the pin's sends are exactly the send's alert.
                let send_alerts: Vec<String> = send.alert.into_iter().collect();
                assert_eq!(bracketed(result, "alerts"), send_alerts, "{line}");
                // The list reply: one entry, the echoed invoice, code 8 and
                // the committed ids — or no entry at all.
                match &send.managers {
                    None => assert!(bracketed(result, "lists").is_empty(), "{line}"),
                    Some(reply) => {
                        let pin_lists = bracketed(result, "lists");
                        assert_eq!(pin_lists.len(), 1, "{line}");
                        let entry = &pin_lists[0];
                        let (invoice_part, rest) = entry
                            .split_once(" code=")
                            .unwrap_or_else(|| panic!("{line}"));
                        assert_eq!(invoice_part, format!("invoice={invoice}"), "{line}");
                        let (code, rest) =
                            rest.split_once(" ids=").unwrap_or_else(|| panic!("{line}"));
                        assert_eq!(code, "8", "{line}");
                        let ids_part = rest
                            .rsplit_once(" estate=")
                            .unwrap_or_else(|| panic!("{line}"))
                            .0;
                        assert_eq!(ids(ids_part), reply.managers, "{line}");
                    }
                }
                // The stored settings: the flush writes the committed list
                // when the delta changed one and nothing when it did not —
                // the recording is what the P2.0e4.w4 store swap arrives
                // against.
                match &send.managers {
                    Some(reply) => assert_eq!(
                        bracketed(result, "stored"),
                        vec![format!("managers={}", joined(&reply.managers))],
                        "{line}"
                    ),
                    None => assert!(bracketed(result, "stored").is_empty(), "{line}"),
                }
                // The live list after the call.
                assert_eq!(
                    gate.managers(),
                    ids(result.rsplit_once("managers=").unwrap().1),
                    "{line}"
                );
            }
            if let Some(rest) = line.strip_prefix("bans ") {
                ban_rows += 1;
                let (head, result) = rest
                    .split_once(" -> ")
                    .unwrap_or_else(|| panic!("{line} carries no result"));
                let fields: Vec<&str> = head.split(' ').collect();
                assert_eq!(fields.len(), 9, "{line}");
                let named = |prefix: &str| -> &str {
                    fields
                        .iter()
                        .copied()
                        .find_map(|field| field.strip_prefix(prefix))
                        .unwrap_or_else(|| panic!("{line} names no {prefix}"))
                };
                let bits: i32 = named("bits=").parse().unwrap();
                let actor = actor(named("actor="));
                let user = target(named("user="));
                // The gate answers from the identities and the permissions
                // world alone: the seed fields rebuild the estate for the
                // frame-side replay (`frame/tests/estate_bans.rs`), and the
                // presence rows run in an enforcing world's scene.
                let gate = match fields[0] {
                    "enforce" | "presence" => {
                        fixture_gate(StaffPermissions::Enforce, owner, vec![manager])
                    }
                    "enforce-god" => fixture_god_gate(owner, vec![manager]),
                    "bypass" => fixture_gate(StaffPermissions::Bypass, owner, vec![manager]),
                    "nomodule" => fixture_gate(StaffPermissions::NoModule, owner, vec![manager]),
                    other => panic!("{line}: the row names no world {other}"),
                };
                let send = gate.estate_access_delta(actor, invoice, bits as i16, user);
                if result == "gate=false" {
                    // The outer gate refused: the handler never ran, and
                    // the ban delta is the pin's silent drop.
                    assert_eq!(send, EstateDeltaSend::default(), "{line}");
                    continue;
                }
                let alerts = bracketed(result, "alerts");
                let bans = send
                    .bans
                    .as_ref()
                    .unwrap_or_else(|| panic!("{line} routes no ban delta"));
                assert_eq!(bans.invoice, invoice, "{line}");
                assert_eq!(bans.target, user, "{line}");
                assert_eq!(bans.add, bits & BAN_ADD != 0, "{line}");
                assert_eq!(bans.remove, bits & BAN_REMOVE != 0, "{line}");
                assert_eq!(bans.need_reply, bits & NO_REPLY == 0, "{line}");
                // The permissions read (1068): the recorded administrator
                // alert is the pin's answer for the target, and the gate's
                // flag carries it. The remove branch asks nothing, and no
                // row records an administrator alert for a remove.
                assert_eq!(
                    bans.target_is_admin,
                    alerts
                        .iter()
                        .any(|text| text == "Cannot ban a Administrator"),
                    "{line}"
                );
                // The owner-only gate (1206-1210) runs after the ban branch
                // and only on the manager bits: its alert rides beside the
                // ban payload, which the flush still answers — the pin's
                // `continue` there leaves the queued ban reply for the
                // flush (877-884).
                let refused = alerts.iter().any(|text| text == PERMISSIONS_ALERT);
                assert_eq!(send.alert.is_some(), refused, "{line}");
                let lists = bracketed(result, "lists");
                match &send.managers {
                    None => assert!(
                        !lists.iter().any(|entry| entry.contains(" code=8 ")),
                        "{line}: no code-8 entry without the commit"
                    ),
                    Some(reply) => {
                        let entry = lists
                            .iter()
                            .find(|entry| entry.contains(" code=8 "))
                            .unwrap_or_else(|| panic!("{line} records no code-8 entry"));
                        let ids_part = entry
                            .split_once(" ids=")
                            .unwrap_or_else(|| panic!("{line}: the entry carries no ids"))
                            .1
                            .rsplit_once(" estate=")
                            .unwrap_or_else(|| panic!("{line}: the entry carries no estate"))
                            .0;
                        assert_eq!(ids(ids_part), reply.managers, "{line}");
                        assert_eq!(gate.managers(), reply.managers, "{line}");
                    }
                }
            }
            if let Some(rest) = line.strip_prefix("access ") {
                access_rows += 1;
                let (head, result) = rest
                    .split_once(" -> ")
                    .unwrap_or_else(|| panic!("{line} carries no result"));
                let fields: Vec<&str> = head.split(' ').collect();
                assert_eq!(fields.len(), 7, "{line}");
                let named = |prefix: &str| -> &str {
                    fields
                        .iter()
                        .copied()
                        .find_map(|field| field.strip_prefix(prefix))
                        .unwrap_or_else(|| panic!("{line} names no {prefix}"))
                };
                let bits: i32 = named("bits=").parse().unwrap();
                let world = fields[0];
                let agent = actor(named("actor="));
                let user = target(named("user="));
                // The gate answers from the identities, the permissions world
                // and the cached level alone: the seed fields rebuild the
                // estate for the frame-side replay
                // (`frame/tests/estate_access.rs`), which holds the live
                // allow and ban lists this gate does not.
                let gate = match world {
                    "enforce" => fixture_gate(StaffPermissions::Enforce, owner, vec![manager]),
                    "bypass" => fixture_gate(StaffPermissions::Bypass, owner, vec![manager]),
                    "nomodule" => fixture_gate(StaffPermissions::NoModule, owner, vec![manager]),
                    "enforce-grid-god" => fixture_grid_god_gate(owner, vec![manager]),
                    other => panic!("{line}: the row names no world {other}"),
                };
                let send = gate.estate_access_delta(agent, invoice, bits as i16, user);
                if result == "gate=false" {
                    // The outer gate refused: the handler never ran, and the
                    // allow delta is the pin's silent drop.
                    assert_eq!(send, EstateDeltaSend::default(), "{line}");
                    access_dropped += 1;
                    continue;
                }
                if world == "bypass" && named("actor=") == "nil" {
                    // The divergence docs/found/Q617.md records, on the allow
                    // bits: the pin's worker recheck (927–933) refuses nil —
                    // `IsAdministrator` and `IsEstateManager` each reject the
                    // zero id before any bypass answer (617–619, 674–676) —
                    // while Ferroan's bypass answers true at its one door and
                    // routes the delta. The row stays the pin's refusal; a
                    // recording that moved makes this branch wrong, not the
                    // gate.
                    assert_eq!(
                        bracketed(result, "alerts"),
                        vec![PERMISSIONS_ALERT.to_owned()],
                        "{line}"
                    );
                    assert!(bracketed(result, "lists").is_empty(), "{line}");
                    assert!(send.alert.is_none(), "{line}");
                    assert!(send.access.is_some(), "{line}: Ferroan routes it");
                    access_diverged += 1;
                    continue;
                }
                // The alerts the gate owns, and only these: an allow row
                // carries no manager bit, so the owner-only gate (1206) never
                // runs, and the pin's recheck answers for every actor this
                // table names outside the bypass-nil branch above. The cap's
                // alert (967) and the ban branch's (1071) are the frame's.
                let alerts = bracketed(result, "alerts");
                assert!(
                    !alerts.iter().any(|text| text == PERMISSIONS_ALERT),
                    "{line}: no owner-only refusal without the manager bits"
                );
                assert!(send.alert.is_none(), "{line}");
                // The routing: the allow payload on the allow bits, the ban
                // payload on the ban bits, and never the manager payload.
                assert!(send.managers.is_none(), "{line}: no manager bits");
                if bits & (ALLOW_ADD | ALLOW_REMOVE) != 0 {
                    let access = send
                        .access
                        .as_ref()
                        .unwrap_or_else(|| panic!("{line} routes no allow delta"));
                    assert_eq!(access.invoice, invoice, "{line}");
                    assert_eq!(access.target, user, "{line}");
                    assert_eq!(access.add, bits & ALLOW_ADD != 0, "{line}");
                    assert_eq!(access.remove, bits & ALLOW_REMOVE != 0, "{line}");
                    assert_eq!(access.need_reply, bits & NO_REPLY == 0, "{line}");
                } else {
                    assert!(send.access.is_none(), "{line}");
                }
                match &send.bans {
                    None => assert_eq!(bits & (BAN_ADD | BAN_REMOVE), 0, "{line}"),
                    Some(bans) => {
                        assert_eq!(bans.invoice, invoice, "{line}");
                        assert_eq!(bans.target, user, "{line}");
                        assert_eq!(bans.add, bits & BAN_ADD != 0, "{line}");
                        assert_eq!(bans.remove, bits & BAN_REMOVE != 0, "{line}");
                        assert_eq!(bans.need_reply, bits & NO_REPLY == 0, "{line}");
                        // The target read (1068): the recorded administrator
                        // alert is the pin's answer for the target, and the
                        // gate's flag carries it. No access row's remove
                        // branch records one, and none carries a remove bit
                        // beside an add.
                        assert_eq!(
                            bans.target_is_admin,
                            alerts
                                .iter()
                                .any(|text| text == "Cannot ban a Administrator"),
                            "{line}"
                        );
                    }
                }
            }
            if let Some(rest) = line.strip_prefix("group ") {
                group_rows += 1;
                let (head, result) = rest
                    .split_once(" -> ")
                    .unwrap_or_else(|| panic!("{line} carries no result"));
                let fields: Vec<&str> = head.split(' ').collect();
                assert_eq!(fields.len(), 6, "{line}");
                let named = |prefix: &str| -> &str {
                    fields
                        .iter()
                        .copied()
                        .find_map(|field| field.strip_prefix(prefix))
                        .unwrap_or_else(|| panic!("{line} names no {prefix}"))
                };
                let bits: i32 = named("bits=").parse().unwrap();
                let world = fields[0];
                let agent = actor(named("actor="));
                let user = target(named("user="));
                // The gate answers from the identities and the permissions world
                // alone: the group seed rebuilds the estate for the frame-side
                // replay (`frame/tests/estate_groups.rs`), which holds the live
                // allowed-groups list this gate does not.
                let gate = match world {
                    "enforce" => fixture_gate(StaffPermissions::Enforce, owner, vec![manager]),
                    "bypass" => fixture_gate(StaffPermissions::Bypass, owner, vec![manager]),
                    "nomodule" => fixture_gate(StaffPermissions::NoModule, owner, vec![manager]),
                    other => panic!("{line}: the row names no world {other}"),
                };
                let send = gate.estate_access_delta(agent, invoice, bits as i16, user);
                if result == "gate=false" {
                    // The outer gate refused: the handler never ran, and the
                    // group delta is the pin's silent drop.
                    assert_eq!(send, EstateDeltaSend::default(), "{line}");
                    group_dropped += 1;
                    continue;
                }
                if world == "bypass" && named("actor=") == "nil" {
                    // The divergence docs/found/Q617.md records, on the group
                    // bits: the pin's worker recheck (927–933) refuses nil —
                    // `IsAdministrator` and `IsEstateManager` each reject the
                    // zero id before any bypass answer (617–619, 674–676) —
                    // while Ferroan's bypass answers true at its one door and
                    // routes the delta. The row stays the pin's refusal; a
                    // recording that moved makes this branch wrong, not the
                    // gate.
                    assert_eq!(
                        bracketed(result, "alerts"),
                        vec![PERMISSIONS_ALERT.to_owned()],
                        "{line}"
                    );
                    assert!(bracketed(result, "lists").is_empty(), "{line}");
                    assert!(send.alert.is_none(), "{line}");
                    assert!(send.groups.is_some(), "{line}: Ferroan routes it");
                    group_diverged += 1;
                    continue;
                }
                // The alerts the gate owns, and only these: the owner-only gate
                // (1206–1210) runs only on the manager bits and only refuses an
                // actor that is not the owner or an administrator, which on this
                // table is the manager in enforcement. Every other recorded alert
                // belongs to a branch the frame runs and
                // `frame/tests/estate_groups.rs` compares sentence by sentence —
                // the group cap's at 1022, and the ban branch's four on the one
                // case carrying bits 64 or 128, whose administrator refusal the
                // bypass and handler-less worlds answer for the target. A fifth
                // text would be a branch neither side ports.
                let alerts = bracketed(result, "alerts");
                let refused = alerts.iter().any(|text| text == PERMISSIONS_ALERT);
                assert_eq!(
                    refused,
                    bits & (MANAGER_ADD | MANAGER_REMOVE) != 0
                        && world == "enforce"
                        && named("actor=") == "manager",
                    "{line}"
                );
                let lists = bracketed(result, "lists");
                assert_eq!(send.alert.is_some(), refused, "{line}");
                let ban_bits = bits & (BAN_ADD | BAN_REMOVE) != 0;
                for text in &alerts {
                    assert!(
                        text == PERMISSIONS_ALERT
                            || text == "Estate Allowed groups list is full"
                            || (ban_bits
                                && matches!(
                                    text.as_str(),
                                    "Cannot ban a Administrator"
                                        | "Estate Ban list is full"
                                        | "User is already on the region ban list"
                                        | "User is not on the region ban list"
                                )),
                        "{line}: an alert neither side accounts for, {text}"
                    );
                }
                // The routing: the groups payload on the group bits, and each of
                // the other three only on its own. Every row this branch answers
                // routes, because the mask at the top of `estate_access_delta`
                // drops the request before it reaches here otherwise.
                let groups = send
                    .groups
                    .as_ref()
                    .unwrap_or_else(|| panic!("{line} routes no group delta"));
                assert_eq!(groups.invoice, invoice, "{line}");
                assert_eq!(groups.target, user, "{line}");
                assert_eq!(groups.add, bits & GROUP_ADD != 0, "{line}");
                assert_eq!(groups.remove, bits & GROUP_REMOVE != 0, "{line}");
                match &send.access {
                    None => assert_eq!(bits & (ALLOW_ADD | ALLOW_REMOVE), 0, "{line}"),
                    Some(access) => {
                        assert_eq!(access.invoice, invoice, "{line}");
                        assert_eq!(access.target, user, "{line}");
                        assert_eq!(access.add, bits & ALLOW_ADD != 0, "{line}");
                        assert_eq!(access.remove, bits & ALLOW_REMOVE != 0, "{line}");
                        assert_eq!(access.need_reply, bits & NO_REPLY == 0, "{line}");
                    }
                }
                match &send.bans {
                    None => assert_eq!(bits & (BAN_ADD | BAN_REMOVE), 0, "{line}"),
                    Some(bans) => {
                        assert_eq!(bans.invoice, invoice, "{line}");
                        assert_eq!(bans.target, user, "{line}");
                        assert_eq!(bans.add, bits & BAN_ADD != 0, "{line}");
                        assert_eq!(bans.remove, bits & BAN_REMOVE != 0, "{line}");
                        assert_eq!(bans.need_reply, bits & NO_REPLY == 0, "{line}");
                    }
                }
                match &send.managers {
                    // The refusal at 568–576 commits nothing and keeps the other
                    // three payloads, which is what the pin's `continue` at 1209
                    // leaves queued: the group branch ran at 1015 before the gate
                    // reached 1206, so `enforce manager-adds-group-and-manager`
                    // records the owner-only alert beside the code-2 list and no
                    // code-8 entry. A row without a manager bit records none
                    // either, so the two cases read the same here.
                    None => assert!(
                        !lists.iter().any(|entry| entry.contains(" code=8 ")),
                        "{line}: no code-8 entry without the commit"
                    ),
                    Some(reply) => {
                        assert!(!refused, "{line}: the refusal commits no list");
                        let entry = lists
                            .iter()
                            .find(|entry| entry.contains(" code=8 "))
                            .unwrap_or_else(|| panic!("{line} records no code-8 entry"));
                        let ids_part = entry
                            .split_once(" ids=")
                            .unwrap_or_else(|| panic!("{line}: the entry carries no ids"))
                            .1
                            .rsplit_once(" estate=")
                            .unwrap_or_else(|| panic!("{line}: the entry carries no estate"))
                            .0;
                        assert_eq!(ids(ids_part), reply.managers, "{line}");
                        assert_eq!(gate.managers(), reply.managers, "{line}");
                    }
                }
                // The two recorded fields stand or fall together: the pin sets
                // `changed[thisEstateID]` and `sendGroups[remote_client]` on the
                // two lines that close each branch (1041 and 1043, 1061 and
                // 1063), so the flush stores a changed estate exactly when it
                // sends the code-2 list — and the cap's refusal (1017–1024) sets
                // neither, which is what the two `owner-adds-full*` rows record.
                let reply = bracketed(result, "lists")
                    .iter()
                    .any(|entry| entry.contains(" code=2 "));
                assert_eq!(
                    bracketed(result, "stored").len(),
                    usize::from(reply),
                    "{line}: the stored estate and the code-2 reply"
                );
            }
        }
        // Three worlds against the eleven owner cases and the four actor
        // cases, three worlds against the four actors at the two doors, and
        // the ban rows: twenty-one cases in three worlds, the god world's two
        // and the presence rows' four (Q618). The allow rows (Q619):
        // twenty-two cases in three worlds and the grid-god world's six, of
        // which four the outer gate drops and two are the bypass-nil
        // divergence above. The group rows (Q620): twenty-three cases in three
        // worlds, of which the three `enforce` rows the outer gate drops and
        // the two `bypass nil-actor-*` rows are that same divergence.
        assert_eq!(delta_rows, 45, "the fixture's delta rows");
        assert_eq!(gate_rows, 24, "the fixture's gate rows");
        assert_eq!(ban_rows, 69, "the fixture's ban rows");
        assert_eq!(access_rows, 72, "the fixture's access rows");
        assert_eq!(access_dropped, 4, "the rows the outer gate drops");
        assert_eq!(access_diverged, 2, "the bypass-nil rows that diverge");
        assert_eq!(group_rows, 69, "the fixture's group rows");
        assert_eq!(group_dropped, 3, "the enforce world's three outer drops");
        assert_eq!(group_diverged, 2, "the bypass-nil rows that diverge");
    }

    /// The pin's own `estateexperiencedelta` rows replay through the staff gate
    /// (Q720). [fixtures/estate-delta](../../../fixtures/estate-delta/README.md)
    /// records thirty-eight of them — three permission worlds against the six
    /// add and remove arms, the zero and duplicate skips, the three cap
    /// refusals, the two boundary adds, the 1024 rows and the six fan-out rows —
    /// each run through the pinned `EstateManagementModule`'s handler
    /// (1281-1299), its worker (1312-1571) and the idle flush. What the gate
    /// answers is what is compared here: the alert its recheck (1376-1382)
    /// raises, which of the three list payloads it routes and with which flags,
    /// the fan-out facts, and the two silent drops — the outer gate's (11157)
    /// and the recheck's. The commits, the three cap sentences and the
    /// `setexperience` packets belong to the pin's worker's branches and replay
    /// on the frame side
    /// (`crates/ferroan-scene/src/frame/tests/estate_experiences.rs`).
    #[test]
    fn the_recorded_experience_rows_replay_through_the_staff_gate() {
        assert_eq!(
            include_str!("../../../fixtures/estate-delta/revision.txt").trim(),
            "7dbaf74dd6d4c520d31875b7e37a31fade29323a"
        );
        let text = include_str!("../../../fixtures/estate-delta/cases.txt");

        fn id(text: &str) -> Uuid {
            Uuid::parse_str(text).unwrap()
        }
        fn fixture_gate(
            permissions: StaffPermissions,
            owner: Uuid,
            managers: Vec<Uuid>,
        ) -> StaffGate {
            StaffGate {
                identities: Arc::new(Mutex::new(EstateIdentities { owner, managers })),
                permissions,
                allow_grid_gods: false,
                region_owner_is_god: false,
                region_manager_is_god: false,
                automatic_gods: false,
                implicit_gods: false,
                account_uri: String::new(),
                scope_id: Uuid::nil(),
                levels: Arc::new(Mutex::new(LevelCache::default())),
            }
        }
        let owner = id("00000000-0000-0000-0000-00000000002a");
        let manager = id("00000000-0000-0000-0000-00000000002b");
        let stranger = id("00000000-0000-0000-0000-00000000002c");
        let added = id("00000000-0000-0000-0000-00000000002d");
        let invoice = id("00000000-0000-0000-0000-000000000077");
        let actor = |name: &str| match name {
            "owner" => owner,
            "manager" => manager,
            "stranger" => stranger,
            "nil" => Uuid::nil(),
            other => panic!("the row names no actor {other}"),
        };
        // The `user=` word: parameter 2 of the packet, the **experience** every
        // branch adds or removes (1364) and not a person's id.
        let experience = |name: &str| match name {
            "added" => added,
            "owner" => owner,
            "manager" => manager,
            "stranger" => stranger,
            "zero" => Uuid::nil(),
            // The two boundary rows' targets (Q720): the id past the end of the
            // 0x700 run a `seed_key=7` row seeds, and the run's first id, which
            // the remove at the cap takes and leaves the still-uniform 7-id run
            // the recorded list names from the second.
            "seeded-experience-next" => id("00000000-0000-0000-0000-000000000707"),
            "seeded-experience-first" => id("00000000-0000-0000-0000-000000000700"),
            other => panic!("the row names no experience {other}"),
        };
        let mode = |world: &str| match world {
            "enforce" => StaffPermissions::Enforce,
            "bypass" => StaffPermissions::Bypass,
            "nomodule" => StaffPermissions::NoModule,
            other => panic!("the row names no world {other}"),
        };
        // The pin's `Scene.Permissions.IsAdministrator(agentID)` at 1376, as
        // each world answers it: the handler-less default is true for everyone
        // with no module registered (`Scene.Permissions.cs` 911-924), the
        // bypass value for every real agent (`PermissionsModule.cs` 640-643),
        // and the administrator fold in enforcement, where this fixture's owner
        // and estate manager are no administrators. The recording's fan-out rows
        // do not separate the enforcement reading from true — the estates the
        // walk reaches belong to the same owner, so 1398's filter passes either
        // way — so this is the one value here the fixture cannot witness, and
        // `crate::estate_fanout`'s own tests carry the filter that reads it.
        let is_admin_read = |permissions: StaffPermissions, agent: Uuid| match permissions {
            StaffPermissions::NoModule => true,
            StaffPermissions::Bypass => !agent.is_nil(),
            StaffPermissions::Enforce => false,
        };
        // A bracketed field of a recorded result — `alerts=[…]` — split on the
        // pin's `|` separator; empty brackets record the empty list.
        let bracketed = |result: &str, key: &str| -> Vec<String> {
            let marker = format!("{key}=[");
            let start = result
                .find(&marker)
                .unwrap_or_else(|| panic!("the result carries no {key}: {result}"))
                + marker.len();
            let end = start + result[start..].find(']').unwrap();
            let body = &result[start..end];
            if body.is_empty() {
                Vec::new()
            } else {
                body.split('|').map(str::to_owned).collect()
            }
        };

        let mut rows = 0;
        let mut dropped = 0;
        let mut alerted = 0;
        let mut compared = 0;
        for line in text.lines() {
            let Some(rest) = line.strip_prefix("experience ") else {
                continue;
            };
            rows += 1;
            let (head, result) = rest
                .split_once(" -> ")
                .unwrap_or_else(|| panic!("{line} carries no result"));
            let fields: Vec<&str> = head.split(' ').collect();
            assert_eq!(fields.len(), 9, "{line}");
            let word = |index: usize, prefix: &str| -> &str {
                fields[index]
                    .strip_prefix(prefix)
                    .unwrap_or_else(|| panic!("{line}: field {index} is not {prefix}…"))
            };
            let world = mode(fields[0]);
            let agent = actor(word(2, "actor="));
            let bits: i32 = word(3, "bits=")
                .parse()
                .unwrap_or_else(|error| panic!("{line}: the bits word is not a number: {error}"));
            let target = experience(word(4, "user="));
            let gate = fixture_gate(world, owner, vec![manager]);

            if result.starts_with("gate=false") {
                // The outer gate (11157) refused before the handler ran: the
                // row carries no fields at all and the gate answers its drop.
                assert_eq!(result.trim(), "gate=false", "{line}");
                assert_eq!(
                    gate.estate_experience_delta(agent, invoice, bits as i16, target),
                    EstateExperienceDeltaSend::default(),
                    "{line}: the outer gate's silent return"
                );
                dropped += 1;
                continue;
            }

            let send = gate.estate_experience_delta(agent, invoice, bits as i16, target);
            let alerts = bracketed(result, "alerts");
            // The recheck's alert (1380) is the only one the gate raises: the
            // three cap sentences come out of the worker's branches and the pin
            // sends them from there, so a row that records one records it beside
            // an empty `lists` and an empty `stored`.
            let refused = alerts.iter().any(|text| text == PERMISSIONS_ALERT);
            assert_eq!(
                send.alert.is_some(),
                refused,
                "{line}: the recheck's alert and the recorded one"
            );
            if refused {
                alerted += 1;
                assert_eq!(alerts.len(), 1, "{line}: one alert and no more");
                // The recheck's `continue` routes no branch and no walk, so the
                // alert is the only field this send carries. `is_drop` is false
                // for it on purpose: the region's dispatch posts a drop and
                // returns, and this alert has to reach the frame's feed.
                assert!(
                    send.key.is_none() && send.allowed.is_none() && send.blocked.is_none(),
                    "{line}: the recheck's continue routes no list"
                );
                assert!(
                    send.fan_out.is_none(),
                    "{line}: a refused delta walks no other estate"
                );
                assert!(
                    !send.is_drop(),
                    "{line}: an alert is not a drop, and the frame has to queue it"
                );
                assert!(
                    bracketed(result, "lists").is_empty() && bracketed(result, "stored").is_empty(),
                    "{line}: a refused delta stores nothing"
                );
                continue;
            }
            assert_eq!(
                send.alert, None,
                "{line}: the gate raises no alert of its own"
            );
            compared += 1;

            // The three payloads: one per pair of bits that is set, each carrying
            // that pair's two flags, the echoed invoice, the experience as its
            // target and `needReply` (1368).
            let need_reply = bits & NO_REPLY == 0;
            let routed = [
                (
                    "key",
                    send.key.as_ref(),
                    EXPERIENCE_KEY_ADD,
                    EXPERIENCE_KEY_REMOVE,
                ),
                (
                    "allowed",
                    send.allowed.as_ref(),
                    EXPERIENCE_ALLOWED_ADD,
                    EXPERIENCE_ALLOWED_REMOVE,
                ),
                (
                    "blocked",
                    send.blocked.as_ref(),
                    EXPERIENCE_BLOCKED_ADD,
                    EXPERIENCE_BLOCKED_REMOVE,
                ),
            ];
            for (name, payload, add, remove) in routed {
                let bit = bits & (add | remove);
                match payload {
                    None => assert_eq!(bit, 0, "{line}: {name} routes with no bit"),
                    Some(payload) => {
                        assert_ne!(bit, 0, "{line}: {name} routes with no bit");
                        assert_eq!(payload.invoice, invoice, "{line}: {name}");
                        assert_eq!(
                            payload.target, target,
                            "{line}: {name}'s target is parameter 2"
                        );
                        assert_eq!(payload.add, bit & add != 0, "{line}: {name} add");
                        assert_eq!(payload.remove, bit & remove != 0, "{line}: {name} remove");
                        assert_eq!(payload.need_reply, need_reply, "{line}: {name} 1368");
                    }
                }
            }

            // The fan-out facts: present exactly when either `doOtherEstates` bit
            // is set, which is also exactly when the row names other estates.
            let estates = word(8, "estates=");
            match &send.fan_out {
                None => {
                    assert_eq!(bits & FAN_OUT_BITS, 0, "{line}");
                    assert_eq!(estates, "none", "{line}: no facts and no others named");
                }
                Some(facts) => {
                    assert_ne!(bits & FAN_OUT_BITS, 0, "{line}");
                    assert_ne!(estates, "none", "{line}: facts without other estates");
                    assert_eq!(facts.agent, agent, "{line}: the requester");
                    assert_eq!(facts.target, target, "{line}: the experience");
                    assert!(
                        !facts.manager_add && !facts.manager_remove,
                        "{line}: this worker has no manager arms"
                    );
                    assert_eq!(
                        facts.is_admin,
                        is_admin_read(world, agent),
                        "{line}: the administrator read at 1376"
                    );
                }
            }
        }
        // Thirty-eight rows: the two the outer gate drops and the one the
        // recheck refuses in the bypass world, the other thirty-five compared
        // against their routing.
        assert_eq!(rows, 38, "the fixture's experience rows");
        assert_eq!(dropped, 2, "the enforce world's two outer drops");
        assert_eq!(alerted, 1, "the bypass world's nil-actor refusal");
        assert_eq!(compared, 35, "the rows the gate compares");
    }
}
