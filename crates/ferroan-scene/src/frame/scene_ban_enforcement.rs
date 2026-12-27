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
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs
//     (the ban-line config fields 92-93 and 111-120, the ini read 143-148,
//       ParcelsNearPoint 335-355, EnforceBans 358-432, ForceAvatarToPosition
//       434-447, EventManagerOnAvatarEnteringNewParcel 449-465,
//       SendOutNearestBanLine 469-489,
//       EventManagerOnSignificantClientMovement 522-529 and
//       EventManagerOnClientMovement 536-554)
//   Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs
//     (CenterPoint 164-170, GetNearestPoint 179-182,
//       GetNearestPointAlongDirection 185-318, ContainsPoint 399-409,
//       IsEitherBannedOrRestricted 786-808, HasGroupAccess 832-871,
//       IsBannedFromLand 873-888, IsBannedFromLand_inner 890-902,
//       IsRestrictedFromLand 904-919, IsRestrictedFromLand_inner 921-975,
//       IsInLandAccessList 977-986, the UpdateGeometryValues centre average
//       1203-1278)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//     (GetNearestAllowedPosition 6156-6201, GetNearestAllowedParcel
//       6216-6248, GetNearestRegionEdgePosition 6259-6287,
//       GetPositionAtAvatarHeightOrGroundHeight 6289-6302, GetPositionAtGround
//       6305-6308, GetGroundHeight 6128-6131)
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//     (MOVEMENT and SIGNIFICANT_MOVEMENT 190-191, lastKnownAllowedPosition
//       308, posLastSignificantMove 506, the constructor's three position
//       writes 1226, MovingToTarget 444, the AbsolutePosition setter
//       819-848, the Velocity setter 890-905, CheckForSignificantMovement
//       4736-4756, the currentParcelUUID setter 203-230)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (SendAlertMessage 3186-3192)
//   ParcelFlags, ParcelResult and ParcelPropertiesStatus follow OpenMetaverse
//     at libopenmetaverse a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b (NuGet
//     UtopiaSkye.OpenMetaverse 1.2.9), the way the parcels edit table does;
//     the two collision statuses' values are the ones the oracle records out
//     of the assembly the pin links
//   OpenSim-NGC/OpenSim-Tranquillity @
//     7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Ban and access enforcement over the merged P5.4 lists (Q653): the
//! judgement [`is_banned_from_land`] and [`is_restricted_from_land`] make of
//! one parcel and one agent, [`Scene::enforce_bans`]'s alert-then-force
//! branch, the parcel-entry and significant-movement legs that call it, and
//! the nearest-allowed-position walk the forced branch lands on.
//!
//! The pin owns this in `LandManagementModule`, the land channel itself
//! ("No Phase 2 row owns that enforcement",
//! [the land plan](../../../docs/plans/PHASE5-LAND-ESTATES-GROUPS.md) 84), and
//! P5.9a's eject waits on it for its destination
//! ([TASKS.md](../../../TASKS.md) P5.9a: "the destination walking the
//! access-list and ban enforcement Q653 lands"). The legs the row names:
//!
//! - [`Scene::enforce_bans`] (`LandManagementModule.cs` 358-432). The height
//!   gate first (361-368): an avatar above `GetGroundHeight +
//!   BanLineSafeHeight` is cleared of any forced position, its
//!   `lastKnownAllowedPosition` takes its current position and nothing is
//!   enforced. Below it, the restricted judgement answers
//!   `You do not have access to the parcel` and the ban judgement answers
//!   `You are banned from parcel` when forceful bans are on; with forceful
//!   bans off, a banned-and-not-restricted avatar who is already in the
//!   forced set gets `You are banned from parcel, please leave by your own
//!   will` (388) and is then cleared and not enforced (387-391). An enforced
//!   avatar is alerted once (397-399, the forced set being the pin's
//!   once-per-enforcement mark), then lifted to `h + 4` when it is within 4 m
//!   of the safe height (400-406), and otherwise forced to the nearest allowed
//!   position when its last allowed position is inside this parcel
//!   (408-419) or to that position itself (420-423).
//! - [`Scene::force_avatar_to_position`] (434-447): a move-to-target is reset
//!   (439-440), the position is written, `lastKnownAllowedPosition` follows it,
//!   the velocity goes to zero, a sitter stands up (444-445) and the forced set
//!   takes the agent (446). Its god test at 436 never answers from this
//!   caller: the two judgements' exemptions (873-888, 904-919) read the same
//!   `Permissions.IsGod` fold (`Scene.Permissions.cs` 883-895 and 911-923), so
//!   a god is answered before the alert at 397-399. The row's "A god still gets
//!   the alert and is not moved (436)" is not the pin's behaviour;
//!   docs/found/Q653.md records it, and the check stays as the pin writes it.
//! - [`Scene::ban_enforcement_movement`], the tick drive: the pin's
//!   `CheckForSignificantMovement` (`ScenePresence.cs` 4736-4756) fires
//!   `OnClientMovement` past 0.25 m squared and `OnSignificantClientMovement`
//!   past 16.0 m squared, each from the one position it read. The first runs
//!   [`Scene::enforce_bans`] on the parcel under the avatar and, when the
//!   parcel changed, the entry leg (449-465); the second runs
//!   [`Scene::send_out_nearest_ban_line`] (522-529) for a root that is not an
//!   NPC while the show flag is on and the estate is not `TaxFree`.
//!
//! [`Scene::send_out_nearest_ban_line`] (469-489) walks
//! [`Scene::parcels_near_point`] and sends the first banned parcel's
//! properties at [`COLLISION_BANNED`] or the first restricted parcel's at
//! [`COLLISION_NOT_ON_ACCESS_LIST`], `false` snap and `Single` result, and
//! returns after one ("Only send one", 481 and 486). The properties packet is
//! the element [`Scene::parcel_element_with`] builds at the sequence
//! [`Scene::land_sequence`] folds (490-527: a non-snap send stores its own
//! sequence), so the collision status — 480 and 485's first argument into
//! 490's `sequence_id` parameter — becomes the parcel's last sequence and
//! rides `SequenceID` (`LLClientView.cs` 6828), while `RequestResult` stays
//! `ParcelResult.Single` (6824) and `Status` the parcel's own stored value
//! (6836).
//!
//! The nearest-allowed-position walk is [`Scene::get_nearest_allowed_position`]
//! (`Scene.cs` 6156-6201): the nearest parcel that is neither banned nor
//! restricted ([`Scene::get_nearest_allowed_parcel`], 6216-6248, ranking
//! `AllParcels` 327-332 — the land dictionary's values, so a parcel a join's
//! `removeLandObject` (916 into 855) dropped is out of that list and the
//! zeroed slot Ferroan keeps in its vector is skipped), the nearest point of it
//! along the reverse velocity when that is over 1 m and toward its centre
//! otherwise, at avatar height or ground height (6289-6302), and the region
//! edge when no parcel is allowed (6259-6287). The march is
//! [`Scene::nearest_point_along_direction`] (`LandObject.cs` 185-318) over the
//! cell grid, and the centre it walks toward is [`Scene::centre_points`], the
//! same running average `UpdateGeometryValues` (1203-1331) stores, folded for
//! every parcel in one walk of the grid so the ranking reads a stored value
//! and not a per-parcel re-walk.
//!
//! The divergences from the pin are recorded in
//! [docs/found/Q653.md](../../../docs/found/Q653.md) and not hidden here. Five
//! are this row's own:
//!
//! - The teleport-home leg at 412-416 is unreachable at the pin. Its test is
//!   `pos is null` over a `Vector3?` assigned from `GetNearestAllowedPosition`,
//!   which returns a non-nullable `Vector3` (`Scene.cs` 6156 and 6161, the
//!   tree's only two definitions), so the null leg never runs and the forced
//!   position always takes the walk's answer. Ferroan's walk returns a
//!   position and has no null leg; the server-teleport door (Q482c) stays
//!   unwired here because the pin never calls it. TB401 records the dead
//!   branch.
//! - The deny-minors and deny-anonymous branch (923-947) is not ported: it
//!   reads the avatar's `UserFlags`, which the pin caches at login
//!   (`ScenePresence.cs` 1211) and Ferroan's frame carries no source for. A
//!   parcel with the access-list flag off answers not restricted here.
//! - The forced set is a per-presence flag, not the module's `HashSet<UUID>`
//!   (104): a stale entry outlives its avatar in the pin and would answer on
//!   the relogin's fresh presence. Ferroan's flag leaves with the presence.
//! - The tick's split puts this pass before
//!   `note_parcel_crossings`, which owns the parcel stamp, the entry's
//!   properties send and the cross-check. An enforcement that moves the avatar
//!   back inside 0.5 m of its own anchor therefore leaves that pass's gate
//!   closed and its three legs unsent, where the pin's entry handler has
//!   already run them (545-552 reads the position after `EnforceBans`). The
//!   pin's own crash leg — `newover` null after an enforcement that left every
//!   parcel, 548-551 — answers here with no entry, as the pin's null check at
//!   456 would. The split does not move the anchor: `CheckForSignificantMovement`
//!   writes `posLastMove` at 4743 from the one position it read at 4738, ahead
//!   of the trigger that may force the avatar, and nothing else in the pin
//!   writes it but the constructor (1226). That pass therefore leaves a force's
//!   pre-force position on the presence (`Avatar::forced_from`) and the
//!   crossing pass takes it into the anchor instead of the pose the enforcement
//!   left, so the next frame's 0.5 m gate measures the move the enforcement
//!   made and re-enters [`Scene::enforce_bans`] the way the pin's does.
//! - The march's direction is guarded and the march is capped. The pin's
//!   `GetNearestPointAlongDirection` (185-318) normalises by dividing only
//!   when the length is over zero and then marches until the parcel holds the
//!   cell or a step leaves the box; a direction that is not finite, or whose
//!   squares underflow to a zero pair, leaves the loop with no exit — the pin
//!   spins on the static or NaN test point or throws on the bitmap index —
//!   and the loop carries no iteration cap of its own. Ferroan re-tests the
//!   direction after normalisation and refuses a direction that cannot move
//!   (`region.ban-march-direction`), and caps the march at twice the box's
//!   cell count plus eight steps (`region.ban-march-steps`). A refusal takes
//!   the walk down the centre leg the pin's own `nearestPoint ??=`
//!   (`Scene.cs` 6176-6177) provides. TB402 records the reference's unbounded
//!   loop and docs/found/Q653.md the paths a degenerate direction takes.
//!
//! Two more are shared with the merged land walks rather than opened here, and
//! [docs/found/Q653.md](../../../docs/found/Q653.md) records them with the
//! rest: the `Invulnerable` write beside the line send (492-495), which no land
//! walk in Ferroan makes, and the group-member cache `HasGroupAccess` keeps
//! (836, 842), which this port re-reads live instead.

use super::*;

use crate::npc::PresenceType;
use crate::parcels::access::{ACCESS, BAN};
use crate::parcels::edit::flags::{USE_ACCESS_GROUP, USE_ACCESS_LIST, USE_BAN_LIST};
use crate::parcels::{Parcel, ParcelMap};
use ferroan_diag::{Kind, REGION_BAN_MARCH_DIRECTION, REGION_BAN_MARCH_STEPS};
use std::sync::Arc;

/// `LandManagementModule.cs` 388, the alert the pin sends a banned avatar
/// already in the forced set when forceful bans are off.
pub(super) const BAN_LEAVE_OWN_WILL_ALERT: &str =
    "You are banned from parcel, please leave by your own will";
/// 374: the restricted parcel's reason, the test at 372.
pub(super) const NO_ACCESS_ALERT: &str = "You do not have access to the parcel";
/// 382: the banned parcel's reason, forceful bans on, the test at 378.
pub(super) const BANNED_ALERT: &str = "You are banned from parcel";

/// `ParcelPropertiesStatus.CollisionBanned`, the value the pin passes as the
/// `sequence_id` argument of a banned parcel's line send — 480 into
/// `SendLandProperties`'s own parameter name at 490. The OpenMetaverse enum's
/// value, the one the oracle's recording carries out of the assembly the pin
/// links.
pub(super) const COLLISION_BANNED: i32 = -30_000;
/// `ParcelPropertiesStatus.CollisionNotOnAccessList` (485), the same argument.
pub(super) const COLLISION_NOT_ON_ACCESS_LIST: i32 = -40_000;
/// `Constants.LandUnit`: the cell grid's side in metres.
const LAND_UNIT: f32 = 4.0;
/// `ScenePresence.MOVEMENT` (`ScenePresence.cs` 190), as a squared length.
const MOVEMENT_SQ: f32 = 0.25;
/// `ScenePresence.SIGNIFICANT_MOVEMENT` (191), as a squared length.
const SIGNIFICANT_MOVEMENT_SQ: f32 = 16.0;
/// `m_BanLineSafeHeight`'s field initialiser (111).
const BAN_LINE_SAFE_HEIGHT: f32 = 100.0;
/// The `ParcelsNearPoint` sample step and reach (322-324): −8 m to 8 m at
/// 4 m, five samples an axis.
const NEAR_SAMPLE_REACH: i32 = 8;
/// `Scene.TestLandRestrictions` 4598 and 4601: an axis at or past the region's
/// size comes back `RegionSize − 0.5f`, half a metre inside the edge.
const CLAMP_EDGE_INSET: f32 = 0.5;
/// `Scene.cs` 4630: the banned parcel with no parcel to move to. The pin's
/// literal, which names a region crossing although the same-region caller this
/// row ports is the one that reaches it;
/// [docs/found/Q511c.md](../../../docs/found/Q511c.md) records the sentence
/// and its four callers.
const BANNED_NO_PARCEL: &str = "Cannot regioncross into banned parcel.";

/// The `[LandManagement]` ban keys `LandManagementModule.Initialise`
/// (143-148) resolves, at the pin's field initialisers:
/// `m_allowedForcefulBans = true` (92) and `m_showBansLines = true` (93),
/// with `m_BanLineSafeHeight` at its 100.0 initialiser (111). The ini read
/// and its two rules — the 147-148 `DisableParcelBans`-forces-lines-off fold
/// and the safe height's kept-as-read write at 146 — live on the config side,
/// which resolves the three and installs them through the frame's
/// `set_ban_lines` door (Q704, P5.12d); this row carries the fields and the
/// defaults they start at.
///
/// The property's (20, 5000] snap (111-120) is dead at the pin and stays
/// unported, as the teleport-home leg's does (the header's note above): the
/// setter is private with no call site anywhere in `Source/`, and the ini
/// read at 146 writes the field directly, so a configured value outside the
/// range is kept as read. The `LandChannel` copy's wider `>= 20` test
/// (`LandChannel.cs` 87) is dead with it — the class is never constructed
/// anywhere in `Source/` — and [docs/found/Q704.md](../../../../docs/found/Q704.md)
/// records the pair.
#[derive(Clone, Debug, PartialEq)]
pub struct BanLines {
    /// `ShowParcelBansLines` (93): the significant-movement leg sends the
    /// nearest line only while this is on.
    pub show_lines: bool,
    /// `m_allowedForcefulBans` (92): off, a banned-and-not-restricted avatar
    /// is alerted and left.
    pub forceful: bool,
    /// `m_BanLineSafeHeight` (111): the enforcement ceiling above the ground.
    pub safe_height: f32,
}

impl Default for BanLines {
    fn default() -> Self {
        Self {
            show_lines: true,
            forceful: true,
            safe_height: BAN_LINE_SAFE_HEIGHT,
        }
    }
}

/// The presence facts the judgement reads beside the parcel and the agent
/// (`LandObject.cs` 921-975). The pin reads them off the scene inside the
/// judgement; Ferroan's caller holds the presence, so they arrive collected.
#[derive(Clone, Copy, Debug)]
pub(super) struct PresenceFacts {
    /// `m_scene.TryGetScenePresence(avatar, out sp)` (957): false when the
    /// scene holds no presence for the id.
    pub present: bool,
    /// `sp.IsNPC` (959), `ScenePresence.PresenceType`'s flag.
    pub is_npc: bool,
    /// `((INPC)sp.ControllingClient).Owner` (965), the NPC record's owner
    /// (`NPCAvatar.cs` 88, 96). `None` stands for the pin's null client
    /// (962-964).
    pub npc_owner: Option<Uuid>,
    /// [`Scene::has_group_access`], computed once per judgement pass: the
    /// pin's `HasGroupAccess` (947) with its membership cache (832-871).
    pub group_access: bool,
}

/// `LandObject.IsInLandAccessList` (977-986): the first `Access` row for the
/// agent decides, expired or not — the pin returns inside the loop on the
/// first match (982-983), so a later row never reads. `AccessList.Access` is
/// [`ACCESS`].
pub(super) fn is_in_land_access_list(parcel: &Parcel, agent: Uuid, now: i32) -> bool {
    parcel
        .access
        .iter()
        .find(|entry| entry.flags == ACCESS && entry.agent == agent)
        .is_some_and(|entry| entry.expires == 0 || entry.expires > now)
}

/// `LandObject.IsBannedFromLand_inner` (890-902): the ban-list flag, then the
/// first `Ban` row for the agent's expiry (897-898 returns inside the loop).
/// The exemptions are [`ParcelMap::exempts`]'s, read by the two callers
/// (873-888 and 786-808) exactly as the pin reads them outside the `_inner`
/// pair.
pub(super) fn is_banned_from_land_inner(parcel: &Parcel, agent: Uuid, now: i32) -> bool {
    if parcel.flags & USE_BAN_LIST == 0 {
        return false;
    }
    parcel
        .access
        .iter()
        .find(|entry| entry.flags == BAN && entry.agent == agent)
        .is_some_and(|entry| entry.expires == 0 || entry.expires > now)
}

/// `LandObject.IsRestrictedFromLand_inner` (921-975) with the access-list
/// flag on: group access (947), the access list (952), then the NPC branch
/// (955-974) — a zero owner is restricted (968-969), the parcel owner's own
/// entry allows (971-972) and an owned NPC otherwise answers
/// `!IsInLandAccessList(owner)` (974), the judgement Q798 moved onto this row
/// ([TASKS.md](../../../TASKS.md) P5.4c).
///
/// The deny-minors and deny-anonymous branch (923-947) is not ported: it
/// reads `snp.UserFlags` (936), cached at login from the user account
/// (`ScenePresence.cs` 1211), and Ferroan's frame carries no user-flag
/// source. A parcel with the access-list flag off answers not restricted
/// here; docs/found/Q653.md records the gap and the groundwork it waits on.
pub(super) fn is_restricted_from_land_inner(
    parcel: &Parcel,
    agent: Uuid,
    now: i32,
    facts: &PresenceFacts,
) -> bool {
    if parcel.flags & USE_ACCESS_LIST == 0 {
        return false;
    }
    if facts.group_access {
        return false;
    }
    if is_in_land_access_list(parcel, agent, now) {
        return false;
    }
    // 957-960: no presence, or a presence that is not an NPC, is restricted.
    if !facts.present || !facts.is_npc {
        return true;
    }
    // 962-964: the pin's null NPC client answers restricted.
    let Some(owner) = facts.npc_owner else {
        return true;
    };
    // 968-969: an unowned NPC is restricted.
    if owner.is_nil() {
        return true;
    }
    // 971-972: the parcel owner's own NPC is allowed.
    if owner == parcel.owner {
        return false;
    }
    // 974 (Q798): an owned NPC answers its owner's access-list membership.
    !is_in_land_access_list(parcel, owner, now)
}

/// `LandObject.IsBannedFromLand` (873-888): the exemptions, then the inner
/// scan. `TaxFree`, `IsAdministrator`, `IsEstateManagerOrOwner` and the
/// parcel owner are [`ParcelMap::exempts`]'s four, in the pin's order.
pub(super) fn is_banned_from_land(
    parcels: &ParcelMap,
    parcel: &Parcel,
    agent: Uuid,
    now: i32,
) -> bool {
    if parcels.exempts(agent, parcel.owner) {
        return false;
    }
    is_banned_from_land_inner(parcel, agent, now)
}

/// `LandObject.IsRestrictedFromLand` (904-919): the same four exemptions,
/// then the inner judgement.
pub(super) fn is_restricted_from_land(
    parcels: &ParcelMap,
    parcel: &Parcel,
    agent: Uuid,
    now: i32,
    facts: &PresenceFacts,
) -> bool {
    if parcels.exempts(agent, parcel.owner) {
        return false;
    }
    is_restricted_from_land_inner(parcel, agent, now, facts)
}

/// `LandObject.IsEitherBannedOrRestricted` (786-808): the exemptions, then
/// the two inner scans. [`Scene::get_nearest_allowed_parcel`] ranks on it, as
/// 6237 does.
pub(super) fn is_either_banned_or_restricted(
    parcels: &ParcelMap,
    parcel: &Parcel,
    agent: Uuid,
    now: i32,
    facts: &PresenceFacts,
) -> bool {
    if parcels.exempts(agent, parcel.owner) {
        return false;
    }
    is_banned_from_land_inner(parcel, agent, now)
        || is_restricted_from_land_inner(parcel, agent, now, facts)
}

/// What [`Scene::test_land_restrictions`] answers: the pin's `bool` return,
/// its `out string reason`, and the X and Y its two `ref float` parameters
/// carry back. Z rides through untouched, as the pin's signature leaves it —
/// `LocalTeleport` raises it after the call (`ScenePresence.cs` 1943-1957),
/// which is that caller's own leg and not this rule's.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct LandRestriction {
    /// The pin's return value: `true` when the avatar may stand at
    /// `position`, and on the moved leg after the pin wrote the nearest
    /// allowed point back at 4641-4642.
    pub allowed: bool,
    /// `reason`. Empty on every admission and on the no-land refusal, as 4605
    /// and 4645 leave it, and one of the two sentences at 4630 and 4634-4635
    /// when a parcel refuses the agent and no parcel answers the move.
    pub reason: String,
    /// The position to read back: the clamped X and Y, moved to the nearest
    /// parcel that admits the agent when the parcel under them does not.
    pub position: [f32; 3],
}

impl Scene {
    /// `LandObject.HasGroupAccess` (832-871) as the enforcement reads it: the
    /// parcel's group set and the `UseAccessGroup` flag (834), then the
    /// agent's membership. The pin asks the presence's client
    /// (`IsGroupMember`, 841) and falls back to the groups module for an id
    /// with no presence (851-866), caching the answer for
    /// `GROUPMEMBERCACHETIMEOUT` (836, 842). Ferroan's viewer carries the
    /// login membership map the region installs at attach
    /// ([`DeleteRights::groups`], frame.rs 1767-1768), which is that
    /// client's own list; an agent with no viewer — an NPC — has no map here
    /// and answers false, the module-null answer the pin gives at 848-849.
    /// docs/found/Q653.md records the leg.
    fn has_group_access(&self, parcel: &Parcel, agent: Uuid) -> bool {
        if parcel.group.is_nil() || parcel.flags & USE_ACCESS_GROUP == 0 {
            return false;
        }
        self.viewers
            .get(&agent)
            .is_some_and(|viewer| viewer.link.rights.groups.contains_key(&parcel.group))
    }

    /// The presence facts for one agent, collected once per judgement pass.
    fn presence_facts(&self, parcel: &Parcel, agent: Uuid) -> PresenceFacts {
        let (present, is_npc, npc_owner) = match self.presences.get(&agent) {
            Some(avatar) => {
                let is_npc = avatar.presence == PresenceType::Npc;
                let owner = self.npcs.get(&agent).map(|record| record.owner);
                (true, is_npc, owner)
            }
            None => (false, false, None),
        };
        PresenceFacts {
            present,
            is_npc,
            npc_owner,
            group_access: self.has_group_access(parcel, agent),
        }
    }

    /// `Util.UnixTimeSinceEpoch()` (`Util.cs` 1143-1148) through the frame's
    /// wall-clock seam (Q510), the `now` every expiry comparison reads.
    fn ban_now(&self) -> i32 {
        unix_seconds(self.wall_now())
    }

    /// One frame's ban-enforcement drive (Q653): the pin's
    /// `CheckForSignificantMovement` (`ScenePresence.cs` 4736-4756) ban legs,
    /// run for every root the tick's own gates admit, before
    /// `note_parcel_crossings` stamps the parcel — so the entry leg reads the
    /// stamp the way the pin's handler reads `currentParcelUUID` before it
    /// writes it (459-464).
    ///
    /// The child and `NeedInitialData` gates are `note_parcel_crossings`'
    /// (frame.rs 32169-32178): the pin's `Update` returns for a child and
    /// before the movement check while the initial data is still waiting. The
    /// NPC gate is the second leg's own (525); the first leg runs for an
    /// NPC, as `EventManagerOnClientMovement` (538-539) checks the child flag
    /// alone.
    ///
    /// The pin fires both legs from the one position it read at the top of
    /// `CheckForSignificantMovement` (4738), so an enforcement that moves the
    /// avatar does not open the second leg's gate on its own lift. This pass
    /// does the same: the position is read once per avatar and handed to both
    /// legs. [`Scene::send_out_nearest_ban_line`] still re-reads the presence,
    /// as `SendOutNearestBanLine` does at 475, and the entry leg still re-reads
    /// after its enforcement, as 545 does.
    pub(super) fn ban_enforcement_movement(&mut self, map: Option<&Heightmap>) {
        if self.parcels.is_none() {
            return;
        }
        let mut agents = Vec::new();
        for (agent, avatar) in &self.presences {
            if avatar.body.is_child() {
                continue;
            }
            if self
                .viewers
                .get(agent)
                .is_some_and(|viewer| viewer.initial.waiting())
            {
                continue;
            }
            agents.push(*agent);
        }
        for agent in agents {
            // 4738: one read for both legs.
            let position = self
                .presences
                .get(&agent)
                .map(|avatar| avatar.pose.position)
                .unwrap_or([0.0; 3]);
            self.on_client_movement(agent, map, position);
            self.on_significant_client_movement(agent, position);
        }
    }

    /// `EventManagerOnClientMovement` (536-554): the parcel under the avatar
    /// gets [`Scene::enforce_bans`], and when the parcel changed or the stamp
    /// disagrees with it, the entry leg's enforcement (449-465). The entry's
    /// `SendLandUpdate` and its stamp are `note_parcel_crossings'`
    /// (`deliver_notify`, 15119-15125, and the stamp at 30889-30890), which
    /// runs after this pass and compares the same unstamped value, so the two
    /// legs fire together.
    /// `EventManagerOnClientMovement` (536-554). Its own read of
    /// `AbsolutePosition` (541) is the value `CheckForSignificantMovement`
    /// read at 4738 with nothing between the two, so this pass hands that one
    /// value down rather than reading a second time.
    fn on_client_movement(&mut self, agent: Uuid, map: Option<&Heightmap>, position: [f32; 3]) {
        if !significant_move_ban(self.last_move_of(agent), position) {
            return;
        }
        let Some(parcels) = self.parcels.clone() else {
            return;
        };
        // 541-543: the parcel under the avatar, before any enforcement.
        let Some(over) = parcels
            .at_metres(position[0], position[1])
            .map(|parcel| parcel.local_id)
        else {
            return;
        };
        let now = self.ban_now();
        {
            let Some(parcel) = parcels.by_local_id(over) else {
                return;
            };
            let facts = self.presence_facts(parcel, agent);
            self.enforce_bans(agent, parcel, &parcels, map, now, &facts);
        }
        // 545-552: the position after the enforcement. A null `newover` is
        // the pin's crash leg (548-551 reads `newover.LandData` with no null
        // check); Ferroan answers it with no entry, as the handler's own null
        // test (459) would.
        let moved = {
            let Some(avatar) = self.presences.get(&agent) else {
                return;
            };
            avatar.pose.position
        };
        let Some(newover) = parcels
            .at_metres(moved[0], moved[1])
            .map(|parcel| (parcel.local_id, parcel.id))
        else {
            return;
        };
        // The handler's re-check (459-460) is the whole of the trigger's two
        // clauses: `over != newover` opens the door, and the handler answers
        // on the stamp alone. The stamp is still the pre-entry value here.
        let stamped = self.presences.get(&agent).and_then(|avatar| avatar.parcel);
        if stamped == Some(newover.1) {
            return;
        }
        let Some(new_parcel) = parcels.by_local_id(newover.0) else {
            return;
        };
        let now = self.ban_now();
        let facts = self.presence_facts(new_parcel, agent);
        self.enforce_bans(agent, new_parcel, &parcels, map, now, &facts);
    }

    /// `ScenePresence.posLastMove`'s read for the gate. The tick's
    /// `note_parcel_crossings` owns the write (frame.rs 32199); this pass runs
    /// before it and reads the same seam.
    fn last_move_of(&self, agent: Uuid) -> [f32; 3] {
        self.presences
            .get(&agent)
            .map(|avatar| avatar.last_move)
            .unwrap_or([0.0; 3])
    }

    /// `EventManagerOnSignificantClientMovement` (522-529): a child and an
    /// NPC answer here — the child was answered by the caller's gate — and
    /// the line send runs only while the show flag is on and the estate is
    /// not `TaxFree`, the pin's `m_scene.RegionInfo.EstateSettings.TaxFree`
    /// (527) read off the frame's live estate model.
    /// `EventManagerOnSignificantClientMovement` (522-529), whose gate is
    /// `CheckForSignificantMovement`'s second test (4747-4751) over the same
    /// once-read position. The handler itself reads no position; the one the
    /// line send works from is `SendOutNearestBanLine`'s own read at 471.
    fn on_significant_client_movement(&mut self, agent: Uuid, position: [f32; 3]) {
        let anchor = {
            let Some(avatar) = self.presences.get(&agent) else {
                return;
            };
            if avatar.presence == PresenceType::Npc {
                return;
            }
            avatar.pos_last_significant_move
        };
        if !significant_move_far(anchor, position) {
            return;
        }
        // 4750: the anchor moves with the position that fired it.
        if let Some(avatar) = self.presences.get_mut(&agent) {
            avatar.pos_last_significant_move = position;
        }
        let tax_free = self.region_info.estate.tax_free;
        if !self.ban_lines.show_lines || tax_free {
            return;
        }
        self.send_out_nearest_ban_line(agent);
    }

    /// `LandManagementModule.EnforceBans` (358-432), the row's centre.
    ///
    /// The height gate (361-368) reads `GetGroundHeight` off the region's
    /// heightmap the way the frame's own steps do (30914), plus
    /// [`BanLines::safe_height`]. An avatar above it is cleared and not
    /// enforced.
    ///
    /// The forced set is the per-presence flag the module doc records: the
    /// pin's `forcedPosition` (104) keyed by UUID, read at 387 and 397 and
    /// written at 365, 389, 414, 428 and 446.
    ///
    /// The teleport-home leg (412-416) is not ported: its `pos is null` test
    /// never holds at the pin (the module doc's first divergence, TB401), so
    /// the walk's answer is always what [`Scene::force_avatar_to_position`]
    /// takes.
    ///
    /// The pin's `bool` return — 357's "returns true if enforced" — is kept
    /// though both callers here discard it, as 464 and 545 discard it, so the
    /// oracle records the value the C# side produces for every row.
    /// `pub(super)` so the oracle replay can compare that value against the
    /// port's own: its `enforce` drive calls this method directly, as the
    /// pin's oracle calls `EnforceBans(GetLandObject(x, y), avatar)`, instead
    /// of reading the bool off the forced set the pin's structure makes it
    /// equivalent to.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn enforce_bans(
        &mut self,
        agent: Uuid,
        parcel: &Parcel,
        parcels: &Arc<ParcelMap>,
        map: Option<&Heightmap>,
        now: i32,
        facts: &PresenceFacts,
    ) -> bool {
        let agentpos = {
            let Some(avatar) = self.presences.get(&agent) else {
                return false;
            };
            avatar.pose.position
        };
        let ground = ground_height(map, agentpos);
        let h = ground + self.ban_lines.safe_height;
        let zdif = agentpos[2] - h;
        if zdif > 0.0 {
            // 364-368: above the safe height the avatar is clear.
            self.set_forced(agent, false);
            self.set_last_known_allowed(agent, agentpos);
            return false;
        }

        let mut ban = false;
        let mut reason = String::new();
        if is_restricted_from_land(parcels, parcel, agent, now, facts) {
            // 372-376.
            reason = NO_ACCESS_ALERT.to_owned();
            ban = true;
        }
        if is_banned_from_land(parcels, parcel, agent, now) {
            if self.ban_lines.forceful {
                // 378-383: forceful bans on, the ban answers and overwrites
                // the restricted reason, as 382's assignment does.
                reason = BANNED_ALERT.to_owned();
                ban = true;
            } else if !ban {
                // 384-392: forceful bans off and not restricted. The alert is
                // the forced set's, the set is cleared and nothing runs.
                if self.is_forced(agent) {
                    self.send(
                        &agent,
                        AvatarPacket::Alert(BAN_LEAVE_OWN_WILL_ALERT.to_owned()),
                    );
                }
                self.set_forced(agent, false);
                self.set_last_known_allowed(agent, agentpos);
                return false;
            }
        }

        if !ban {
            // 426-431: clear and not enforced.
            self.set_forced(agent, false);
            self.set_last_known_allowed(agent, agentpos);
            return false;
        }

        // 397-399: the alert once per enforcement, the forced set being the
        // pin's mark. A god never reaches it: the exemption both judgements
        // read (873-888, 904-919) is the same `Permissions.IsGod` fold as
        // `force_avatar_to_position`'s test at 436.
        if !self.is_forced(agent) {
            self.send(&agent, AvatarPacket::Alert(reason));
        }

        if zdif > -4.0 {
            // 400-406: within 4 m of the safe height, lift and force.
            let mut pos = agentpos;
            pos[2] = h + 4.0;
            self.force_avatar_to_position(agent, pos);
            return true;
        }

        let last = self
            .presences
            .get(&agent)
            .map(|avatar| avatar.last_known_allowed)
            .unwrap_or([0.0; 3]);
        if parcels.contains_point(parcel.local_id, last[0] as i32, last[1] as i32) {
            // 408-419: the last allowed position is inside this parcel, so
            // the walk answers. The pin's `pos is null` leg (412-416) never
            // runs (TB401), and the forced position takes the walk's answer.
            let pos = self.get_nearest_allowed_position(agent, map, None);
            self.force_avatar_to_position(agent, pos);
        } else {
            // 420-423: outside it, the avatar goes back to where it was last
            // allowed.
            self.force_avatar_to_position(agent, last);
        }
        true
    }

    /// `LandManagementModule.ForceAvatarToPosition` (434-447).
    ///
    /// The god test (436) is [`Scene::is_god`], the pin's `Permissions.IsGod`
    /// fold, and it never answers from this caller: the exemptions
    /// `IsBannedFromLand` (875-885) and `IsRestrictedFromLand` (906-916) read
    /// that same instance, so a god is answered before the alert at 397-399 and
    /// before this call. The check stays as the pin writes it, and the forced
    /// set is not written when it answers — the early return sitting above the
    /// add at 446. docs/found/Q653.md records the row's sentence against it.
    ///
    /// The move-to-target reset (439-440) is [`Body::reset_move_to_target`];
    /// the position, the velocity and the sit-stand writes follow the pin's
    /// order, the position write being the one `teleport_bot` (BotManager.cs
    /// 650-659) and the hop path already make: the pose is the actor's read
    /// in Ferroan (`ScenePresence.cs` 788-790's getter, mirrored at
    /// motion.rs 700).
    ///
    /// The pin's `StandUp` (444-445) releases the seat controls and the
    /// script permissions beside the stand (3344-3357); that release is the
    /// core-release lifecycle's, a later row's, as `inbound.rs`'s STAND_UP
    /// reconciliation records (645-648). [`Body::stand_up`] is the stand
    /// itself.
    fn force_avatar_to_position(&mut self, agent: Uuid, position: [f32; 3]) {
        if self.is_god(agent) {
            return;
        }
        let Some(avatar) = self.presences.get_mut(&agent) else {
            return;
        };
        // 439-440: `MovingToTarget` (ScenePresence.cs 444) and
        // `ResetMoveToTarget` (3311-3328).
        if avatar.body.move_to().is_some() {
            let now = clock_ms(Instant::now());
            avatar.body.reset_move_to_target(now);
        }
        // 4738 and 4743: the pin read the position once at the top of
        // `CheckForSignificantMovement` and wrote it to `posLastMove` ahead of
        // the trigger that reaches here, so the 0.5 m anchor stays where the
        // avatar stood when the enforcement started and the next frame's gate
        // opens on the move this call is about to make. `note_parcel_crossings`
        // runs after this pass and takes the value from here. The first force
        // of the tick owns it: the entry leg can force a second time on the
        // same tick and 4743 wrote once, from the one read.
        avatar.forced_from.get_or_insert(avatar.pose.position);
        // 441: `AbsolutePosition = position` (the setter 819-848).
        avatar.pose.position = position;
        // 442: `lastKnownAllowedPosition = position`.
        avatar.last_known_allowed = position;
        // 443: `Velocity = Vector3.Zero` (the setter 890-905), the pose's
        // velocity and the body's two, as `teleport_bot` writes them.
        avatar.pose.velocity = [0.0; 3];
        avatar.body.halt_command();
        // 444-445: `IsSitting` (1020) and `StandUp`.
        if avatar.body.is_sitting() {
            avatar.body.stand_up();
        }
        // 446: `forcedPosition.Add(avatar.UUID)`.
        avatar.forced = true;
    }

    /// The forced set's read (387, 397).
    fn is_forced(&self, agent: Uuid) -> bool {
        self.presences
            .get(&agent)
            .is_some_and(|avatar| avatar.forced)
    }

    /// The forced set's write (365, 389, 414, 428, 446).
    fn set_forced(&mut self, agent: Uuid, forced: bool) {
        if let Some(avatar) = self.presences.get_mut(&agent) {
            avatar.forced = forced;
        }
    }

    /// `lastKnownAllowedPosition`'s write (366, 390, 429).
    fn set_last_known_allowed(&mut self, agent: Uuid, position: [f32; 3]) {
        if let Some(avatar) = self.presences.get_mut(&agent) {
            avatar.last_known_allowed = position;
        }
    }

    /// `LandManagementModule.SendOutNearestBanLine` (469-489): the presence,
    /// then the parcels near its position in [`Scene::parcels_near_point`]'s
    /// sample order, the first banned one answering at [`COLLISION_BANNED`]
    /// and the first restricted one at [`COLLISION_NOT_ON_ACCESS_LIST`], and
    /// one send per call (481, 486).
    ///
    /// The pin's null and deleted-presence test (472-473) is Ferroan's
    /// membership test: the frame holds no deleted-presence state, as the
    /// server-teleport door's own note records (scene_state.rs 44-50). The
    /// pin's `SendLandProperties` NPC return (497-498) never fires from this
    /// caller, the significant-movement leg having answered NPCs at 525.
    fn send_out_nearest_ban_line(&mut self, agent: Uuid) {
        let Some(parcels) = self.parcels.clone() else {
            return;
        };
        let position = {
            let Some(avatar) = self.presences.get(&agent) else {
                return;
            };
            avatar.pose.position
        };
        let now = self.ban_now();
        for local_id in self.parcels_near_point(&parcels, position) {
            let Some(parcel) = parcels.by_local_id(local_id) else {
                continue;
            };
            let facts = self.presence_facts(parcel, agent);
            if is_banned_from_land(&parcels, parcel, agent, now) {
                self.send_ban_line_properties(agent, parcel.local_id, COLLISION_BANNED);
                return;
            }
            if is_restricted_from_land(&parcels, parcel, agent, now, &facts) {
                self.send_ban_line_properties(agent, parcel.local_id, COLLISION_NOT_ON_ACCESS_LIST);
                return;
            }
        }
    }

    /// The one properties packet the row closes on: `LandObject.SendLandProperties`
    /// (490-527) at the collision status the line send passes, `false` snap
    /// and `LAND_RESULT_SINGLE` left where the merged builder keeps it
    /// (469-489's `(int)ParcelResult.Single`, 0). The status is the
    /// `sequence_id` argument — 490's own parameter name for it — so the
    /// sequence fold ([`Scene::land_sequence`], a non-snap send storing its
    /// own sequence at 510-519) makes the status the parcel's last sequence
    /// and the element carries it at `SequenceID` (521-525, `LLClientView.cs`
    /// 6828), the field the viewer reads. `RequestResult` stays 0 (6824), as
    /// every other land send's does.
    ///
    /// The pin's `Invulnerable` write beside the send (492-495) is not here:
    /// no land walk writes it in Ferroan, as frame.rs 15692-15705 records,
    /// and this row opens no gap of its own.
    fn send_ban_line_properties(&mut self, agent: Uuid, local_id: i32, status: i32) {
        let sequence = self.land_sequence(local_id, status, false);
        let Some(element) = self.parcel_element_with(local_id, sequence, false) else {
            return;
        };
        self.emit_parcel(agent, &element);
    }

    /// `LandManagementModule.ParcelsNearPoint` (335-355): the 5×5 samples at
    /// 4 m steps from −8 m to 8 m, the parcel under each, distinct, in sample
    /// order. The pin's list holds land-object references and `Contains`
    /// compares them (345-347); Ferroan's holds local ids, the same identity
    /// the references carry, read back through `by_local_id`.
    fn parcels_near_point(&self, parcels: &ParcelMap, position: [f32; 3]) -> Vec<i32> {
        let mut near: Vec<i32> = Vec::new();
        let mut x = -NEAR_SAMPLE_REACH;
        while x <= NEAR_SAMPLE_REACH {
            let mut y = -NEAR_SAMPLE_REACH;
            while y <= NEAR_SAMPLE_REACH {
                if let Some(parcel) =
                    parcels.at_metres(position[0] + x as f32, position[1] + y as f32)
                    && !near.contains(&parcel.local_id)
                {
                    near.push(parcel.local_id);
                }
                y += 4;
            }
            x += 4;
        }
        near
    }

    /// `Scene.TestLandRestrictions` (`Scene.cs` 4593-4647 at Pin10
    /// `7dbaf74dd6`): the land rule for one position and one agent, and the leg
    /// `ScenePresence.LocalTeleport` runs before it moves an avatar
    /// (`ScenePresence.cs` 1940-1941). Q511c's row, P4.G14.1c.
    ///
    /// Four legs, in the pin's order. The row names the refusal only; the other
    /// three are parts of the same function and are ported with it, because a
    /// port that took the `return false` and left the clamp behind would move
    /// the avatar somewhere the pin never sends it.
    ///
    /// * **The clamp** (4595-4603). An axis below 0 becomes 0; one at or past
    ///   the region's size becomes the size less 0.5; both are written back
    ///   whatever the rest answers. The pin reads `RegionInfo.RegionSizeX/Y`,
    ///   which on the frame is [`Scene::sim_geo`]'s size — the same field
    ///   frame.rs 33932-33933 reads for the same question, and the same one
    ///   `ScenePresence.LocalTeleport`'s own clamp at 1914-1938 reads, so the
    ///   two clamps in one call cannot disagree. This is not
    ///   [`Scene::region_metres`]: that derives the extent from the loaded land
    ///   grid and answers `Constants.RegionSize` when there is none, while the
    ///   pin's field is the configured size whatever the land holds. The two
    ///   agree for a region whose land covers it, which is every region
    ///   `ferroan-region` builds, and the config field is the one named here.
    ///   The clamp is observable only on the admitting legs, because
    ///   `LocalTeleport` returns at 1941 and throws `newpos` away on a refusal.
    /// * **The god** (4606-4607), answered before the parcel is looked at.
    ///   `Scene.Permissions.IsGod` (`Scene.Permissions.cs` 883-895) answers
    ///   `true` when no handler is registered, and [`Scene::is_god`] answers
    ///   `true` under `PermissionMode::NoModule` for the same reason.
    /// * **The parcel under the clamped position** (4609-4612).
    ///   `LandChannel.GetLandObject(posX, posY)` reaches
    ///   `LandManagementModule.GetLandObject(float, float)`, which truncates to
    ///   a cell and refuses a point outside the region; [`ParcelMap::at_metres`]
    ///   is that. A null land object refuses with an empty reason.
    /// * **The ban and the access list** (4613-4645), read through the same two
    ///   judgements every other land walk in this module reads —
    ///   [`is_banned_from_land`] and [`is_restricted_from_land`] — so the rule
    ///   has one copy and not a second. When either refuses,
    ///   `GetNearestAllowedParcel` (6216-6248) ranks the parcels and
    ///   `LandObject.GetNearestPoint` (179-182) marches to the nearest one that
    ///   lets the agent in, and the call **succeeds on the move**: 4641-4642
    ///   write the point back and 4645-4646 admit. It refuses only when no
    ///   parcel answers, and then with the pin's own sentence for the case.
    ///
    /// The two sentences are the pin's. 4634-4635's `String.Format` argument is
    /// spelled here with Rust's named placeholder, which fills the same text
    /// from the one argument, so the sentence a caller sees is byte for byte
    /// the pin's; a `const` cannot serve as a `format!` string with arguments.
    ///
    /// The pin's four callers, and whether Ferroan reaches this rule from each,
    /// are listed in [docs/found/Q511c.md](../../../docs/found/Q511c.md).
    pub(super) fn test_land_restrictions(
        &self,
        agent: Uuid,
        position: [f32; 3],
    ) -> LandRestriction {
        // `RegionInfo.RegionSizeX/Y`, through the one read the local-teleport
        // door shares.
        let (size_x, size_y) = self.region_size_metres();
        let mut out = position;
        // 4595-4603, the pin's two `if`/`else if` chains, one per axis.
        out[0] = if out[0] < 0.0 {
            0.0
        } else if out[0] >= size_x {
            size_x - CLAMP_EDGE_INSET
        } else {
            out[0]
        };
        out[1] = if out[1] < 0.0 {
            0.0
        } else if out[1] >= size_y {
            size_y - CLAMP_EDGE_INSET
        } else {
            out[1]
        };
        if self.is_god(agent) {
            // 4606-4607: admitted, `reason` as 4605 left it.
            return LandRestriction {
                allowed: true,
                reason: String::new(),
                position: out,
            };
        }
        // 4609-4612: no land channel answers a null land object, and a point
        // outside the region is no cell of it. Both refuse with an empty
        // reason, as 4605 left it.
        let Some(parcels) = self.parcels.clone() else {
            return LandRestriction {
                allowed: false,
                reason: String::new(),
                position: out,
            };
        };
        let Some(parcel) = parcels.at_metres(out[0], out[1]) else {
            return LandRestriction {
                allowed: false,
                reason: String::new(),
                position: out,
            };
        };
        let now = self.ban_now();
        let facts = self.presence_facts(parcel, agent);
        let banned = is_banned_from_land(&parcels, parcel, agent, now);
        let restricted = is_restricted_from_land(&parcels, parcel, agent, now, &facts);
        if !banned && !restricted {
            // 4644-4646: the parcel lets the agent in.
            return LandRestriction {
                allowed: true,
                reason: String::new(),
                position: out,
            };
        }
        // 4618-4624: rank the parcels, then march inside the one that answers.
        // The pin's three-argument `GetNearestAllowedParcel` (6156-6159)
        // forwards a null `excludeParcel`, so no parcel is set aside here —
        // unlike an eject, which refuses the parcel its target stands on.
        let centres = self.centre_points(&parcels);
        let moved = self
            .get_nearest_allowed_parcel(&parcels, agent, out, &centres, None)
            .and_then(|index| {
                let chosen = &parcels.parcels()[index];
                self.nearest_point(&parcels, chosen, [out[0], out[1], 0.0], centres[index])
            });
        match moved {
            // 4639-4643 then 4645-4646: the move succeeded, so the call admits
            // at the new position and the reason is cleared again.
            Some(point) => {
                out[0] = point[0];
                out[1] = point[1];
                LandRestriction {
                    allowed: true,
                    reason: String::new(),
                    position: out,
                }
            }
            // 4626-4637: nothing answers. The banned case speaks first, as the
            // pin's `if (banned)` does, so an agent both banned and off every
            // access list reads the ban sentence.
            None => {
                let name = self.region_info.sim_name.as_str();
                let reason = if banned {
                    BANNED_NO_PARCEL.to_owned()
                } else {
                    format!(
                        "Denied access to private region {name}: You are not on the access list for that region."
                    )
                };
                LandRestriction {
                    allowed: false,
                    reason,
                    position: out,
                }
            }
        }
    }

    /// `Scene.GetNearestAllowedPosition` (6156-6201), the walk the forced
    /// branch lands on. `exclude` is the pin's `excludeParcel` argument: the
    /// local id of a parcel the ranking must not answer, or `None`.
    ///
    /// Q653's caller passes `None` — 411 calls the one-argument form, which
    /// forwards null (6156-6159) — so its `dest != excludeParcel` test (6185)
    /// is the comparison against null: any parcel under the last allowed
    /// position answers, and none falls through to the edge. Q658a's eject
    /// passes the parcel the target stands on (2612), which the ranking skips
    /// (6233) and the backup test refuses.
    pub(super) fn get_nearest_allowed_position(
        &self,
        agent: Uuid,
        map: Option<&Heightmap>,
        exclude: Option<i32>,
    ) -> [f32; 3] {
        let Some(parcels) = self.parcels.clone() else {
            return self.nearest_region_edge_position(agent, map);
        };
        let (position, velocity, last) = {
            let Some(avatar) = self.presences.get(&agent) else {
                return self.nearest_region_edge_position(agent, map);
            };
            (
                avatar.pose.position,
                avatar.pose.velocity,
                avatar.last_known_allowed,
            )
        };
        // The centres the ranking reads and the centre leg marches toward,
        // folded once per enforcement over the grid rather than per parcel.
        let centres = self.centre_points(&parcels);
        let Some(index) =
            self.get_nearest_allowed_parcel(&parcels, agent, position, &centres, exclude)
        else {
            // 6196-6200: no allowed parcel, the region edge.
            return self.nearest_region_edge_position(agent, map);
        };
        let parcel = &parcels.parcels()[index];
        // 6168-6176: the reverse velocity when it is over 1 m long, the
        // centre otherwise.
        let dir = [-velocity[0], -velocity[1], -velocity[2]];
        let dirlen = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
        let nearest = if dirlen > 1.0 {
            self.nearest_point_along_direction(&parcels, parcel, position, dir)
        } else {
            None
        };
        let nearest =
            nearest.or_else(|| self.nearest_point(&parcels, parcel, position, centres[index]));
        if let Some(point) = nearest {
            // 6179-6181: at avatar height or ground height.
            return self.position_at_avatar_height_or_ground(agent, map, point[0], point[1]);
        }
        // 6184-6191: the ultimate backup. The pin compares the two
        // `ILandObject` references (6185), so with no exclusion any parcel
        // under the last allowed position answers the position itself, and
        // with one it answers unless the parcel there is the excluded one. A
        // position under no parcel at all compares null against a non-null
        // exclusion and answers the position too, which is why the
        // no-exclusion arm keeps the `is_some()` test and the excluded arm
        // takes `is_none_or`.
        let dest = parcels.at_metres(last[0], last[1]);
        let answers = match exclude {
            None => dest.is_some(),
            Some(excluded) => dest.is_none_or(|parcel| parcel.local_id != excluded),
        };
        if answers {
            return last;
        }
        self.nearest_region_edge_position(agent, map)
    }

    /// `Scene.GetNearestAllowedParcel` (6216-6248): the nearest parcel that
    /// is neither banned nor restricted, ranked by centre distance with a
    /// strict `<`, so the first in map order wins a tie. The pin's
    /// `AllParcels()` is the land dictionary's values (327-332); Ferroan's is
    /// the map's local-id order less the slots a join removed, which carry no
    /// key in the pin's dictionary either (the skip below). The centres are
    /// [`Scene::centre_points`]'s one fold of the grid, read by parcel order,
    /// so the ranking walks the parcel list and not the cell grid per parcel.
    fn get_nearest_allowed_parcel(
        &self,
        parcels: &ParcelMap,
        agent: Uuid,
        position: [f32; 3],
        centres: &[[f32; 2]],
        exclude: Option<i32>,
    ) -> Option<usize> {
        let now = self.ban_now();
        let mut best: Option<(f32, usize)> = None;
        for (index, parcel) in parcels.parcels().iter().enumerate() {
            // A parcel a join removed is not in the list the pin ranks. The
            // pin's `AllParcels` (327-332) is the land dictionary's values and
            // `performFinalLandJoin`'s `removeLandObject` (916 into 855) took
            // the slave's key out of it, so `GetNearestAllowedParcel`'s walk
            // over `AllParcels()` (6221) never sees the slave. Ferroan's slot
            // stays in the vector with its local id zeroed (`parcels::join`'s
            // 916 comment), and a zeroed slot is not a parcel here either:
            // `by_local_id` refuses an id below 1 (parcels.rs 440-446) and
            // `join`'s own `sample` refuses one, both on the pin's dictionary
            // holding no such key. Ranking it anyway puts a parcel with no
            // cell at `[0, 0]` (`centre_points`' empty arm) into a strict `<`
            // ranking it can win, and then the march never finds `local_id` 0
            // in the grid, the walk falls to the ultimate backup (6184-6191)
            // and `enforce_bans` (701-706) writes the last allowed position —
            // a point inside the parcel the avatar is banned from. The slot is
            // therefore skipped here, the one walk that ranks the vector
            // rather than the grid.
            if parcel.local_id < 1 {
                continue;
            }
            // 6233's first conjunct, which the pin tests before the ban test:
            // the excluded parcel is not ranked whatever its access list says,
            // so the parcel an eject's target stands on never answers its own
            // eject. `exclude` is the parcel's local id, the identity
            // [`ParcelMap::by_local_id`] ranks on; the pin compares the
            // `ILandObject` references.
            if Some(parcel.local_id) == exclude {
                continue;
            }
            let facts = self.presence_facts(parcel, agent);
            if is_either_banned_or_restricted(parcels, parcel, agent, now, &facts) {
                continue;
            }
            let centre = centres[index];
            let dx = centre[0] - position[0];
            let dy = centre[1] - position[1];
            let distance = dx * dx + dy * dy;
            match best {
                Some((current, _)) if distance >= current => {}
                _ => best = Some((distance, index)),
            }
        }
        best.map(|(_, index)| index)
    }

    /// `Scene.GetNearestRegionEdgePosition` (6259-6287): the nearer edge
    /// pair, at 0.5 m inside it, at avatar height or ground height. The
    /// region size is the loaded land grid's metre extent — the pin reads
    /// `RegionInfo.RegionSizeX/Y`, and the grid is built at that size over
    /// `Constants.LandUnit` cells, so the two are the same number for a
    /// region whose land covers it.
    fn nearest_region_edge_position(&self, agent: Uuid, map: Option<&Heightmap>) -> [f32; 3] {
        let position = self
            .presences
            .get(&agent)
            .map(|avatar| avatar.pose.position)
            .unwrap_or([0.0; 3]);
        let (size_x, size_y) = self.region_metres();
        let half_x = size_x * 0.5;
        let half_y = size_y * 0.5;
        let x_distance = if position[0] < half_x {
            position[0]
        } else {
            size_x - position[0]
        };
        let y_distance = if position[1] < half_y {
            position[1]
        } else {
            size_y - position[1]
        };
        if x_distance < y_distance {
            // 6272-6277: the vertical edge.
            let x = if position[0] < half_x {
                0.5
            } else {
                size_x - 0.5
            };
            self.position_at_avatar_height_or_ground(agent, map, x, position[1])
        } else {
            // 6279-6286: the horizontal edge.
            let y = if position[1] < half_y {
                0.5
            } else {
                size_y - 0.5
            };
            self.position_at_avatar_height_or_ground(agent, map, position[0], y)
        }
    }

    /// `Scene.GetPositionAtAvatarHeightOrGroundHeight` (6289-6302): the
    /// ground point, the avatar's own height over two, 0.8 m when the
    /// presence carries no appearance, and never below the avatar's current
    /// Z.
    fn position_at_avatar_height_or_ground(
        &self,
        agent: Uuid,
        map: Option<&Heightmap>,
        x: f32,
        y: f32,
    ) -> [f32; 3] {
        let mut ground = [x, y, ground_height(map, [x, y, 0.0])];
        let height = self.avatar_height(agent);
        ground[2] += height.map(|h| h * 0.5).unwrap_or(0.8);
        let current = self
            .presences
            .get(&agent)
            .map(|avatar| avatar.pose.position[2])
            .unwrap_or(f32::NEG_INFINITY);
        if current > ground[2] {
            ground[2] = current;
        }
        ground
    }

    /// `ScenePresence.Appearance.AvatarHeight` (6293): the viewer's look for
    /// a served agent and the NPC seat's for one, `None` standing for the
    /// pin's null appearance (6292-6295).
    fn avatar_height(&self, agent: Uuid) -> Option<f32> {
        if let Some(viewer) = self.viewers.get(&agent) {
            return Some(viewer.link.look.height);
        }
        self.presences
            .get(&agent)
            .and_then(|avatar| avatar.npc.as_ref())
            .map(|seat| seat.look.height)
    }

    /// The region's metre extent from the loaded land grid, for the edge
    /// walk. A region with no land answers the frame's default extent, the
    /// same stand-in `step_avatars` makes (30909-30912).
    fn region_metres(&self) -> (f32, f32) {
        match self.parcels.as_ref() {
            Some(parcels) => {
                let (width, height) = parcels.extents();
                (width as f32 * LAND_UNIT, height as f32 * LAND_UNIT)
            }
            None => (walk::DEFAULT_EXTENT, walk::DEFAULT_EXTENT),
        }
    }

    /// `RegionInfo.RegionSizeX/Y` as floats, the two figures
    /// [`Scene::test_land_restrictions`] narrows a position against at
    /// `Scene.cs` 4598 and 4602 and `ScenePresence.LocalTeleport` narrows its
    /// own against at 1920, 1922, 1933 and 1935 (`ScenePresence.cs` 1909-2000).
    /// Both are metres already (`SimulatorGeo::size`, the default 256,
    /// `simulator_data.rs` 284-286), so the cast is the C# `uint` to `float`
    /// promotion the pin's comparisons get for free and carries no scaling —
    /// unlike [`Scene::region_metres`], which reads the loaded land grid in
    /// cells and multiplies by [`LAND_UNIT`]. The two are different figures for
    /// a region whose land grid is not the region's size, and this rule reads
    /// the region's size. One copy, because the two doors that read it must not
    /// be able to disagree.
    pub(super) fn region_size_metres(&self) -> (f32, f32) {
        (self.sim_geo.size.0 as f32, self.sim_geo.size.1 as f32)
    }

    /// `LandObject.CenterPoint` (164-170) over the pin's
    /// `UpdateGeometryValues` average (1203-1278): the running average of the
    /// parcel's cells, x outer and y inner in the pin's loop order (1221),
    /// the first cell seeding it (1234-1241) and every later one folding
    /// `(avg * count + cell) / (count + 1)` (1244-1246), then
    /// `average * LandUnit + 2` (1276-1278). An empty parcel answers zero
    /// (1257-1260). The pin stores the average on the land object at load;
    /// Ferroan's map keeps the cells and not the average, so this recomputes
    /// it. One walk of the grid folds every parcel's cells at once, in the
    /// grid's own x-outer, y-inner order, so each parcel's cells fold in the
    /// sequence the pin's per-object walk gives it and the value is the same
    /// one — but `GetNearestAllowedParcel` (6216-6248) ranks every parcel on
    /// its centre, and walking the grid once per parcel there would be
    /// O(parcels × cells) `at_cell` probes per enforcement (about a million
    /// on a 256 m region of 4×4-cell parcels), so the averages are computed
    /// in the single pass the grid costs and read back by parcel order.
    fn centre_points(&self, parcels: &ParcelMap) -> Vec<[f32; 2]> {
        let (width, height) = parcels.extents();
        let parcels_len = parcels.parcels().len();
        // The pin's `avgx`/`avgy`, `tempArea` and `needFirst` (1209-1246),
        // one set per parcel. `tempArea` is the pin's `int`, carried as the
        // float the two products (1245-1246) and the divisor (1246) make of
        // it.
        let mut avg = vec![[0.0f32; 2]; parcels_len];
        let mut count = vec![0.0f32; parcels_len];
        let mut first = vec![true; parcels_len];
        for x in 0..width {
            for y in 0..height {
                let Some(found) = parcels.at_cell(x as usize, y as usize) else {
                    continue;
                };
                // `at_cell` reached this parcel by `local_id - 1` (373-379)
                // and the load builds the vector in local-id order, so that
                // is its index here; the guards keep a map that ever broke
                // that order dropping the cell instead of indexing past the
                // vector, with no unwrap on the id.
                let Some(index) = usize::try_from(found.local_id)
                    .ok()
                    .and_then(|id| id.checked_sub(1))
                else {
                    continue;
                };
                if index >= parcels_len {
                    continue;
                }
                let (cx, cy) = (x as f32, y as f32);
                if first[index] {
                    avg[index] = [cx, cy];
                    first[index] = false;
                } else {
                    // 1244-1246: keeping the previous odd average.
                    avg[index] = [
                        (avg[index][0] * count[index] + cx) / (count[index] + 1.0),
                        (avg[index][1] * count[index] + cy) / (count[index] + 1.0),
                    ];
                }
                count[index] += 1.0;
            }
        }
        let half = LAND_UNIT / 2.0;
        avg.into_iter()
            .enumerate()
            .map(|(index, average)| {
                if count[index] == 0.0 {
                    [0.0, 0.0]
                } else {
                    [average[0] * LAND_UNIT + half, average[1] * LAND_UNIT + half]
                }
            })
            .collect()
    }

    /// `LandObject.GetNearestPoint` (179-182): the march toward the centre,
    /// on the centre [`Scene::centre_points`] already folded for the pass.
    fn nearest_point(
        &self,
        parcels: &ParcelMap,
        parcel: &Parcel,
        position: [f32; 3],
        centre: [f32; 2],
    ) -> Option<[f32; 2]> {
        self.nearest_point_along_direction(
            parcels,
            parcel,
            position,
            [centre[0] - position[0], centre[1] - position[1], 0.0],
        )
    }

    /// `LandObject.GetNearestPointAlongDirection` (185-318), the march: the
    /// cell under the position answers itself when the parcel holds it
    /// (197-198), a zero direction answers null (200-201), the direction
    /// normalises (203) and Ferroan re-tests it, refusing a direction that
    /// cannot move, the AABB's cells bound the walk (205-254),
    /// [`march_to_held_cell`] steps until the parcel holds the cell or the
    /// walk leaves the box, under the iteration cap (256-268), and the answer
    /// is snapped inside the found cell on the dominant axis (270-317).
    ///
    /// The pin reads `LandBitmap[(int)cell]`, the parcel's own grid over the
    /// region; Ferroan's cell grid holds the parcel's local id per cell, so
    /// the test is [`ParcelMap::at_cell`], the same predicate
    /// `ContainsPoint` (399-409) makes. A cell outside the grid answers
    /// nothing here where the pin's index would throw; the AABB tests bound
    /// the walk inside the parcel either way. The box the clip reads is the
    /// one [`ParcelMap::update_geometry`] stores at region open
    /// (`scene_open.rs` 136), the metre pair `LandObject.cs` 1295-1322
    /// computes over the same cell grid, so the march reads the stored box
    /// rather than computing a second one of it.
    fn nearest_point_along_direction(
        &self,
        parcels: &ParcelMap,
        parcel: &Parcel,
        position: [f32; 3],
        mut direction: [f32; 3],
    ) -> Option<[f32; 2]> {
        let mut test_x = position[0] / LAND_UNIT;
        let mut test_y = position[1] / LAND_UNIT;
        if cell_holds(parcels, test_x, test_y, parcel.local_id) {
            // 197-198: already here.
            return Some([position[0], position[1]]);
        }
        if direction[0] == 0.0 && direction[1] == 0.0 {
            // 200-201: nowhere to look.
            return None;
        }
        // 203: `direction.Normalize()`, the XY plane the 185-188 overload projects onto.
        let length = (direction[0] * direction[0] + direction[1] * direction[1]).sqrt();
        if length > 0.0 {
            direction[0] /= length;
            direction[1] /= length;
        } else {
            direction[0] = 0.0;
            direction[1] = 0.0;
        }
        // Ferroan's guard on the march's direction, where the pin marches on
        // whatever the normalisation leaves (TB402): a non-finite component
        // makes every test of the march false — `cell_holds` refuses NaN and
        // the bounds tests refuse NaN — and the zero pair the underflow arm
        // above writes steps nowhere, so on either the loop's only exits, the
        // held cell and the bounds, never fire and the region thread spins.
        // The direction arrives from `avatar.pose.velocity` through
        // `GetNearestAllowedPosition`'s `dirlen > 1.0` test (6170-6174 — an
        // infinite velocity passes it, and its division above leaves NaN) or
        // from the centre pair, so it is outside input. The refusal takes the
        // walk down the centre leg the pin's own `nearestPoint ??=`
        // (Scene.cs 6176-6177) provides; the rule convention reports one
        // direction measured and the one that broke it.
        if !(direction[0].is_finite() && direction[1].is_finite())
            || (direction[0] == 0.0 && direction[1] == 0.0)
        {
            ferroan_diag::refuse(REGION_BAN_MARCH_DIRECTION, Kind::Hard, 1, 1, "ban-march");
            return None;
        }
        let min_x = (parcel.aabb_min[0] / LAND_UNIT) as i32;
        let max_x = (parcel.aabb_max[0] / LAND_UNIT) as i32;
        let min_y = (parcel.aabb_min[1] / LAND_UNIT) as i32;
        let max_y = (parcel.aabb_max[1] / LAND_UNIT) as i32;
        // 205-254: the AABB clip, per axis and per direction sign.
        if direction[0] > 0.0 {
            if test_x >= max_x as f32 {
                return None;
            }
            if test_x < min_x as f32 {
                test_x = min_x as f32;
            }
        } else if direction[0] < 0.0 {
            if test_x < min_x as f32 {
                return None;
            }
            if test_x >= max_x as f32 {
                test_x = max_x as f32 - 1.0;
            }
        } else if test_x < min_x as f32 || test_x >= max_x as f32 {
            return None;
        }
        if direction[1] > 0.0 {
            if test_y >= max_y as f32 {
                return None;
            }
            if test_y < min_y as f32 {
                test_y = min_y as f32;
            }
        } else if direction[1] < 0.0 {
            if test_y < min_y as f32 {
                return None;
            }
            if test_y >= max_y as f32 {
                test_y = max_y as f32 - 1.0;
            }
        } else if test_y < min_y as f32 || test_y >= max_y as f32 {
            return None;
        }
        // 256-268: the march, under Ferroan's iteration cap. The bounds
        // tests run after the step, as they do in the pin, and every test
        // answers null.
        let [test_x, test_y] = march_to_held_cell(
            parcels,
            parcel,
            test_x,
            test_y,
            [direction[0], direction[1]],
        )?;
        // 270-317: the snap inside the found cell.
        let mut test = [test_x * LAND_UNIT, test_y * LAND_UNIT];
        if direction[0].abs() > direction[1].abs() {
            if direction[0] < 0.0 {
                test[0] += LAND_UNIT - 0.5;
            } else {
                test[0] += 0.5;
            }
            let mut ftmp = test[0] - position[0];
            ftmp /= direction[0];
            ftmp = ftmp.abs();
            ftmp *= direction[1];
            ftmp += position[1];
            if ftmp < test[1] + 0.5 {
                ftmp = test[1] + 0.5;
            } else {
                test[1] += LAND_UNIT - 0.5;
                if ftmp > test[1] {
                    ftmp = test[1];
                }
            }
            test[1] = ftmp;
        } else {
            if direction[1] < 0.0 {
                test[1] += LAND_UNIT - 0.5;
            } else {
                test[1] += 0.5;
            }
            let mut ftmp = test[1] - position[1];
            ftmp /= direction[1];
            ftmp = ftmp.abs();
            ftmp *= direction[0];
            ftmp += position[0];
            if ftmp < test[0] + 0.5 {
                ftmp = test[0] + 0.5;
            } else {
                test[0] += LAND_UNIT - 0.5;
                if ftmp > test[0] {
                    ftmp = test[0];
                }
            }
            test[0] = ftmp;
        }
        Some(test)
    }
}

/// The march itself (`LandObject.cs` 256-268) under Ferroan's iteration cap:
/// step the test point along `direction` until the parcel holds the cell or
/// the walk leaves the box, the bounds tests running after the step as they
/// do in the pin, and every test answering null. The pin's loop carries no
/// cap of its own; its exits are the held-cell test and the four bounds
/// tests, and a direction that steps nowhere — NaN, or the zero pair an
/// underflowing normalisation leaves — fires none of them (TB402).
///
/// The cap is twice the parcel's box cell count plus eight steps, and no
/// direction that survives the guard in
/// [`Scene::nearest_point_along_direction`] reaches it: a normalised
/// direction is a unit vector, its dominant component moves at least 1/√2 of
/// every step, and the dominant axis crosses the box in at most √2·min(W,H)
/// steps, so the walk leaves the box — or holds a cell — within
/// √2·min(W,H)+2 steps; min(W,H) ≥ 1 gives W·H ≥ max(W,H), and
/// 2·W·H+8 > √2·min(W,H)+2 for every box. The cap therefore bounds a
/// direction some future caller slips past the guards, and the frame test
/// drives the loop with the zero direction the guards refuse upstream to pin
/// the refusal and its readout. The mutation battery measured the backstop:
/// with the guard deleted, or either half of its test dropped, the cap turns
/// every spin into this bounded rejection under the other id, and those
/// mutants die on the direction counter's assertion rather than on a hang —
/// the guard's refusal is what makes the cap's rejection the right one, and
/// the cap is what makes a broken guard a readout rather than a hang.
pub(super) fn march_to_held_cell(
    parcels: &ParcelMap,
    parcel: &Parcel,
    mut test_x: f32,
    mut test_y: f32,
    direction: [f32; 2],
) -> Option<[f32; 2]> {
    let min_x = (parcel.aabb_min[0] / LAND_UNIT) as i32;
    let max_x = (parcel.aabb_max[0] / LAND_UNIT) as i32;
    let min_y = (parcel.aabb_min[1] / LAND_UNIT) as i32;
    let max_y = (parcel.aabb_max[1] / LAND_UNIT) as i32;
    // The box's cell count, the spans saturating in i64: the aabb pair is
    // computed inside the crate and clamped to the region, but the march's
    // bound must not be the thing a corrupted pair overflows.
    let cells = (i64::from(max_x) - i64::from(min_x))
        .max(0)
        .saturating_mul((i64::from(max_y) - i64::from(min_y)).max(0));
    let cap = cells.saturating_mul(2).saturating_add(8) as u64;
    let mut steps: u64 = 0;
    while !cell_holds(parcels, test_x, test_y, parcel.local_id) {
        if steps >= cap {
            // The capacity convention: the cap configured, the step count
            // that broke through the observed.
            ferroan_diag::refuse(
                REGION_BAN_MARCH_STEPS,
                Kind::Hard,
                cap,
                steps + 1,
                "ban-march",
            );
            return None;
        }
        steps += 1;
        test_x += direction[0];
        test_y += direction[1];
        if test_x < min_x as f32 || test_x >= max_x as f32 {
            return None;
        }
        if test_y < min_y as f32 || test_y >= max_y as f32 {
            return None;
        }
    }
    Some([test_x, test_y])
}

/// The 0.25 m squared leg's gate, the shape
/// `significant_move` (frame.rs 32142-32147) makes: the squared length of the
/// difference, a NaN difference not passing. `ScenePresence.MOVEMENT` (190)
/// and the `posLastMove` write (4743).
fn significant_move_ban(from: [f32; 3], to: [f32; 3]) -> bool {
    squared_over(from, to, MOVEMENT_SQ)
}

/// The 16.0 m squared leg's gate (`ScenePresence.SIGNIFICANT_MOVEMENT`, 191)
/// over the `posLastSignificantMove` anchor (4747-4751), the same shape.
fn significant_move_far(from: [f32; 3], to: [f32; 3]) -> bool {
    squared_over(from, to, SIGNIFICANT_MOVEMENT_SQ)
}

fn squared_over(from: [f32; 3], to: [f32; 3], bound: f32) -> bool {
    let dx = to[0] - from[0];
    let dy = to[1] - from[1];
    let dz = to[2] - from[2];
    dx * dx + dy * dy + dz * dz > bound
}

/// `Scene.GetGroundHeight` (6128-6131) over the region's heightmap, the same
/// read `step_avatars` makes (30914): the cell of the position, no map
/// answering zero.
fn ground_height(map: Option<&Heightmap>, position: [f32; 3]) -> f32 {
    match map {
        Some(map) => {
            let extent_x = map.width() as f32;
            let extent_y = map.height() as f32;
            walk::terrain_height(Some(map), position, extent_x, extent_y)
        }
        None => 0.0,
    }
}

/// The parcel's own bitmap test at one cell, `LandBitmap[(int)x, (int)y]`
/// (197, 256): a cell outside the grid holds nothing, as the pin's index
/// would throw, and the walk's bounds tests keep it inside the parcel.
fn cell_holds(parcels: &ParcelMap, x: f32, y: f32, local_id: i32) -> bool {
    if !(x.is_finite() && y.is_finite()) || x < 0.0 || y < 0.0 {
        return false;
    }
    let (width, height) = parcels.extents();
    let (x, y) = (x as i32, y as i32);
    if x < 0 || y < 0 || x >= width || y >= height {
        return false;
    }
    parcels
        .at_cell(x as usize, y as usize)
        .is_some_and(|found| found.local_id == local_id)
}
