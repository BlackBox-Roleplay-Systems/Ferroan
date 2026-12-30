// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in
//       the documentation and/or other materials provided with the distribution.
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
//   Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs (Object Returning
//     region: ReturnLandObjects 1913-1988; the primsOverMe field at 63 and its
//     maintenance in LandManagementModule.cs 1136-1154 and 1195-1207)
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//     (CanReturnObjects 1684-1787)
//   Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs
//     (CanReturnObjects 582-605)
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs
//     (ReturnObjectsInParcel 1994-2055)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// ObjectReturnType and the GroupPowers return bits follow OpenMetaverse at
// libopenmetaverse a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b (NuGet
// UtopiaSkye.OpenMetaverse 1.2.9): ParcelManager.cs 44-58, GroupManager.cs
// 418-424.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `LandObject.ReturnLandObjects`: the return-object selection and the
//! permission decision behind it (P5.8, Q657).
//!
//! The UDP `ParcelReturnObjects` reaches this through
//! `LandManagementModule.ReturnObjectsInParcel` (1994-2055). The parcel branch
//! looks the parcel up by local id and asks [`returns_for`] for the objects
//! that leave; the `LocalID == -1` branch — the viewer's Top Colliders and Top
//! Scripts list, which carries specific object ids and no parcel — accepts only
//! [`RETURN_TYPE_SPECIFIC`] and groups the task ids' objects by owner. Each
//! owner's list then faces [`can_return_objects`], the pin's
//! `PermissionsModule.CanReturnObjects` (1684-1787) behind the scene dispatcher
//! (`Scene.Permissions.cs` 582-605), and an allowed list rides to the frame's
//! return path.
//!
//! The pin reads the parcel's objects from `LandObject.primsOverMe` (63), a
//! list the land module maintains from the scene's own events
//! (`EventManagerOnParcelPrimCountAdd` 1136-1143 adds the parcel under an
//! object's position, the 1195-1207 rebuild drops every deleted and attached
//! group, and 1146-1154 removes a leaving group). Ferroan holds no such table:
//! [`returns_for`] answers the same steady state on demand, keeping the roots
//! whose position falls under the parcel — the lookup the maintenance itself
//! runs (`GetLandObject(position.X, position.Y)`, 1138-1141). The one observable
//! the table can add is staleness: an object that moved off the parcel since
//! the last prim-count update still sits in `primsOverMe`, passes the list-level
//! decision against the stale parcel, and meets the parcel of its current
//! position in the `DeRezObjects` recheck (`Scene.Inventory.cs` 2974). A
//! position-read selection cannot stale, so the frame does not repeat the
//! recheck; [docs/found/Q657.md](../../../../docs/found/Q657.md) records the
//! staleness walk and D246 records the choice.
//!
//! The section 5 answer to question 14 (decided 10 December 2026, #627) changes
//! the group-owned sequence: a group-deeded object leaves when
//! `ReturnGroupOwned` is set and a group-set object when `ReturnGroupSet` is
//! set, and neither also requires `ReturnNonGroup` — TB222's third check
//! (1766-1770) does not run for them. An object that is neither still needs
//! `ReturnNonGroup`, as the pin requires. The fixture records the pin's
//! sequence, the replay names every case the divergence changes, and D247
//! records the decision.
//!
//! The observations behind each branch are in
//! [fixtures/return](../../../../fixtures/return/README.md), recorded by
//! `tools/return-oracle` from the pinned methods.

use std::collections::HashMap;

use uuid::Uuid;

use crate::client_flags::PermissionMode;
use crate::parcels::{Parcel, ParcelMap};

/// `ObjectReturnType` (OpenMetaverse `ParcelManager.cs` 44-58). The pin's
/// chain at `LandObject.cs` 1922-1978 names four; `None` and `Sell` select
/// nothing, as every value the chain does not name does.
pub const RETURN_TYPE_NONE: u32 = 0;
/// `ObjectReturnType.Owner` (2): the parcel owner's own objects.
pub const RETURN_TYPE_OWNER: u32 = 1 << 1;
/// `ObjectReturnType.Group` (4): the objects set to the parcel's group.
pub const RETURN_TYPE_GROUP: u32 = 1 << 2;
/// `ObjectReturnType.Other` (8): everyone else's, and every group's but the
/// parcel's when the parcel has one.
pub const RETURN_TYPE_OTHER: u32 = 1 << 3;
/// `ObjectReturnType.List` (16): the packet's owner list.
pub const RETURN_TYPE_LIST: u32 = 1 << 4;
/// `ObjectReturnType.Sell` (32): the pin's chain has no branch, so it selects
/// nothing.
pub const RETURN_TYPE_SELL: u32 = 1 << 5;

/// The one return type the `LocalID == -1` branch accepts
/// (`LandManagementModule.cs` 2009-2014). The pin's enum names no value 1 —
/// the viewer's Top Colliders and Top Scripts return carries it — and every
/// other value is logged as an unknown return type and refused.
pub const RETURN_TYPE_SPECIFIC: u32 = 1;

/// `GroupPowers.ReturnGroupSet` (OpenMetaverse `GroupManager.cs` 420): "Can
/// return objects set to group".
pub const POWER_RETURN_GROUP_SET: u64 = 1 << 33;
/// `GroupPowers.ReturnNonGroup` (`GroupManager.cs` 422): "Can return non-group
/// owned/set objects".
pub const POWER_RETURN_NON_GROUP: u64 = 1 << 34;
/// `GroupPowers.ReturnGroupOwned` (`GroupManager.cs` 424): "Can return group
/// owned objects".
pub const POWER_RETURN_GROUP_OWNED: u64 = 1 << 48;

/// One root the selection reads: the `SceneObjectGroup` fields
/// `ReturnLandObjects` (1913-1980) and `CanReturnObjects` (1684-1787) read.
///
/// Ferroan builds these on demand ([`StoredScene::return_candidates`],
/// `stored_scene.rs`) the way the parcel prim tally builds its inputs, so a
/// candidate is a root of the scene graph — stored or rezzed — that is not
/// hidden and not a link member.
#[derive(Clone, Debug, PartialEq)]
pub struct ReturnCandidate {
    /// The root's local id — the id that leaves the scene.
    pub root: u32,
    /// `SceneObjectGroup.OwnerID`, read from the root part.
    pub owner: Uuid,
    /// `SceneObjectGroup.GroupID`, the root part's.
    pub group: Uuid,
    /// `SceneObjectGroup.AbsolutePosition`: the root's posed position when it
    /// carries one, the stored group position otherwise.
    pub position: [f32; 3],
    /// `SceneObjectGroup.IsAttachment` (`m_isAttachment`, the attach registry).
    /// The rebuild at 1195-1207 drops attachments and `CanReturnObjects`
    /// removes them at 1700-1704; either route answers the same, and the
    /// decision removes them here as the pin's decision does.
    pub attachment: bool,
}

/// The `LandData` fields `CanReturnObjects` reads (1730-1775).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReturnParcel {
    /// `LandData.OwnerID`.
    pub owner: Uuid,
    /// `LandData.GroupID`.
    pub group: Uuid,
    /// `LandData.IsGroupOwned`.
    pub group_owned: bool,
}

impl ReturnParcel {
    /// The stored parcel's own three fields.
    pub fn from_parcel(parcel: &Parcel) -> Self {
        Self {
            owner: parcel.owner,
            group: parcel.group,
            group_owned: parcel.group_owned,
        }
    }
}

/// The region's answers to the pin's permission questions, the
/// [`EditContext`](super::edit::EditContext) shape for this decision.
pub struct ReturnContext<'a> {
    /// `sp.UUID` / `remote_client.AgentId`.
    pub agent: Uuid,
    /// `sp.IsGod` (`ScenePresence.cs` 126, set by `GodController` at 128). The
    /// frame feeds it from the god rule the region installs on the parcel map
    /// and not from a pushed `DeleteRights::is_god`, which answered false in
    /// every shipped region; the two part at the manual toggle, Q876.
    pub is_god: bool,
    /// `PermissionsModule.IsEstateManager(sp.UUID)` (674-681), the estate
    /// owner-or-manager rule the region folds from the parcel map.
    pub estate_staff: bool,
    /// The permissions module's mode, folded from `StaffPermissions` the way
    /// [`EditContext::permissions`](super::edit::EditContext::permissions)
    /// folds it: no module answers true through the dispatcher
    /// (`Scene.Permissions.cs` 584-604), bypass answers the console's forced
    /// value (1687), and enforce keeps the rules below.
    pub permissions: PermissionMode,
    /// `m_bypassPermissionsValue` (initially true; the console's setter is not
    /// ported), the value bypass mode answers.
    pub bypass_value: bool,
    /// `client.GetGroupPowers(ldata.GroupID)` (1743;
    /// `LLClientView.cs` 8474-8481): the login membership map's powers for the
    /// group, 0 for no membership.
    pub group_powers: &'a dyn Fn(Uuid) -> u64,
    /// `m_scene.LandChannel.GetLandObject(pos.X, pos.Y)` (1720-1721) for the
    /// `land is null` path: the parcel under a position, `None` over no land.
    /// The parcel branch of `ReturnObjectsInParcel` passes its parcel instead
    /// and never calls this (1714-1717).
    pub land_at: &'a dyn Fn([f32; 3]) -> Option<ReturnParcel>,
}

/// `ReturnLandObjects`' selection (1913-1980) for one parcel: the objects of
/// the parcel — the `primsOverMe` steady state, read on demand — filtered by
/// the return type and grouped by owner, first-seen order, as the pin's
/// `Dictionary<UUID, List<SceneObjectGroup>>` inserts them.
///
/// The four branches are the pin's chain at 1922-1978: `Owner` keeps the
/// parcel owner's own objects; `Group` keeps the parcel's group's objects and
/// skips the parcel owner's own — the arm's `continue` (1941-1942), inside
/// this call, as no other arm runs in a Group-type one — and a parcel with no
/// group keeps nothing under this type; `Other` keeps everyone the owner and
/// the group rules leave out; `List` keeps the packet's owners'. Every value
/// the chain does not name — `None`, `Sell`, the `LocalID == -1` branch's
/// `1`, and no combination of the forms: the chain compares the raw value
/// against each (1922, 1935, 1950, 1965), never the bits — selects nothing,
/// as the chain's absent branch does.
pub fn returns_for(
    map: &ParcelMap,
    parcel: &Parcel,
    return_type: u32,
    candidates: &[ReturnCandidate],
    owners: &[Uuid],
) -> Vec<(Uuid, Vec<ReturnCandidate>)> {
    let mut groups: Vec<(Uuid, Vec<ReturnCandidate>)> = Vec::new();
    let mut seen: HashMap<Uuid, usize> = HashMap::new();
    for object in candidates {
        // The `primsOverMe` membership: the parcel under the object's
        // position, the lookup the maintenance itself runs (1138-1141).
        let on_parcel = map
            .at_metres(object.position[0], object.position[1])
            .is_some_and(|land| land.id == parcel.id);
        if !on_parcel || !selected(return_type, parcel, object, owners) {
            continue;
        }
        match seen.get(&object.owner) {
            Some(&index) => groups[index].1.push(object.clone()),
            None => {
                seen.insert(object.owner, groups.len());
                groups.push((object.owner, vec![object.clone()]));
            }
        }
    }
    groups
}

/// The pin's filter chain (1922-1978) for one candidate.
fn selected(return_type: u32, parcel: &Parcel, object: &ReturnCandidate, owners: &[Uuid]) -> bool {
    match return_type {
        RETURN_TYPE_OWNER => object.owner == parcel.owner,
        // `LandData.GroupID.IsNotZero()` guards the branch (1935): a parcel
        // with no group answers nothing under this type, as the chain's false
        // condition falls through to the next branch and stops.
        RETURN_TYPE_GROUP => {
            !parcel.group.is_nil() && object.group == parcel.group && object.owner != parcel.owner
        }
        RETURN_TYPE_OTHER => {
            object.owner != parcel.owner && (object.group != parcel.group || parcel.group.is_nil())
        }
        RETURN_TYPE_LIST => owners.contains(&object.owner),
        _ => false,
    }
}

/// The `LocalID == -1` grouping (2016-2035): the task ids' objects grouped by
/// owner, first-seen order. The pin collects into a
/// `Dictionary<UUID, HashSet<SceneObjectGroup>>`, so a repeated id collapses
/// into one entry; the frame resolves the ids and reports the unknowns, and
/// this deduplicates by root.
pub fn group_by_owner(candidates: &[ReturnCandidate]) -> Vec<(Uuid, Vec<ReturnCandidate>)> {
    let mut groups: Vec<(Uuid, Vec<ReturnCandidate>)> = Vec::new();
    let mut seen: HashMap<Uuid, usize> = HashMap::new();
    let mut roots: HashMap<u32, ()> = HashMap::new();
    for object in candidates {
        if roots.insert(object.root, ()).is_some() {
            continue;
        }
        match seen.get(&object.owner) {
            Some(&index) => groups[index].1.push(object.clone()),
            None => {
                seen.insert(object.owner, groups.len());
                groups.push((object.owner, vec![object.clone()]));
            }
        }
    }
    groups
}

/// `PermissionsModule.CanReturnObjects` (1684-1787): the permission decision
/// for one owner's list, which it narrows in place the way the pin's
/// `objects.Remove(g)` does, and answers with the pin's `objects.Count == 0`
/// test (1783-1786).
///
/// The order is the pin's: an attachment never leaves (1700-1704), a
/// privileged user or the object's owner leaves whatever sits under him
/// (1706-1707, `isPrivUser` at 1692), and everyone else faces the land — the
/// parcel the caller resolved, or the parcel under the object's position when
/// the caller passed none (1714-1729). The caller's own land leaves every
/// object under it (1734-1735, "If we own the land outright, then allow").
/// Group-owned land runs the powers sequence (1739-1775)
/// with the section 5 answer to question 14 in place of TB222's third check:
/// a group-deeded object (the object's owner is the land's group) needs
/// `ReturnGroupOwned`, a group-set object (the object's group is the land's
/// group) needs `ReturnGroupSet`, and each leaves on its own bit alone; an
/// object that is neither still needs `ReturnNonGroup`. Non-group land leaves
/// nothing but the privileged and the owner (1778-1780).
///
/// The dispatcher in front of this (`Scene.Permissions.cs` 582-605) answers
/// true with no module registered and resolves the presence from the client;
/// [`ReturnContext::permissions`] carries the folded mode and the frame's
/// caller always has a scene agent, so the pin's `sp is null` true (1689-1690)
/// has no Ferroan counterpart on this path — the auto-return and NPC routes
/// that reach it are Q707's.
pub fn can_return_objects(
    ctx: &ReturnContext<'_>,
    land: Option<ReturnParcel>,
    objects: &mut Vec<ReturnCandidate>,
) -> bool {
    match ctx.permissions {
        PermissionMode::NoModule => return true,
        PermissionMode::Bypass => return ctx.bypass_value,
        PermissionMode::Enforce => {}
    }
    let privileged = ctx.is_god || ctx.estate_staff;
    objects.retain(|object| {
        if object.attachment {
            return false;
        }
        if privileged || object.owner == ctx.agent {
            return true;
        }
        // The `land is not null` shortcut (1714-1717): the parcel branch of
        // `ReturnObjectsInParcel` hands the parcel every candidate sits on,
        // and only the `LocalID == -1` branch resolves per object (1718-1722).
        let land = match land {
            Some(land) => Some(land),
            None => (ctx.land_at)(object.position),
        };
        let Some(land) = land else {
            // `l is null || l.LandData is null` (1725-1729): over no land,
            // nothing leaves.
            return false;
        };
        if land.owner == ctx.agent {
            return true;
        }
        if !land.group_owned {
            // "By default, we can't remove" (1778-1780).
            return false;
        }
        let powers = (ctx.group_powers)(land.group);
        if powers == 0 {
            // "Not a group member, or no rights at all" (1741-1748).
            return false;
        }
        if object.owner == land.group {
            // The group-deeded object (1750-1756). The section 5 answer to
            // question 14 drops the pin's `ReturnNonGroup` requirement (TB222)
            // for this object: the group-owned bit alone answers.
            return powers & POWER_RETURN_GROUP_OWNED != 0;
        }
        if object.group == land.group {
            // The group-set object (1758-1764), same answer.
            return powers & POWER_RETURN_GROUP_SET != 0;
        }
        // Neither (1766-1770): the non-group bit the pin asks here, and the
        // one the section 5 answer leaves in place.
        powers & POWER_RETURN_NON_GROUP != 0
    });
    !objects.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uuid(tail: u128) -> Uuid {
        Uuid::from_u128(tail)
    }

    fn candidate(root: u32, owner: u128, group: Uuid) -> ReturnCandidate {
        ReturnCandidate {
            root,
            owner: uuid(owner),
            group,
            position: [128.0, 128.0, 25.0],
            attachment: false,
        }
    }

    /// No parcel under any position: the `land is null` refusal (1725-1729).
    fn no_land(_position: [f32; 3]) -> Option<ReturnParcel> {
        None
    }

    /// The context's inputs as one struct so a test can vary them without
    /// fighting the closure lifetimes: the powers ride a small table the
    /// context's closures read.
    struct Inputs {
        agent: Uuid,
        is_god: bool,
        estate_staff: bool,
        permissions: PermissionMode,
        bypass_value: bool,
        power_group: Uuid,
        power_value: u64,
    }

    impl Default for Inputs {
        fn default() -> Self {
            Self {
                agent: uuid(0xb1),
                is_god: false,
                estate_staff: false,
                permissions: PermissionMode::Enforce,
                bypass_value: true,
                power_group: Uuid::nil(),
                power_value: 0,
            }
        }
    }

    /// Builds the test context. A macro, not a function: the powers closure
    /// is a literal, and a function returning the context would hand back a
    /// reference to a temporary that dies with the call. At the call site the
    /// literal rides a `let` binding, which keeps it alive.
    macro_rules! context {
        ($inputs:expr) => {
            ReturnContext {
                agent: $inputs.agent,
                is_god: $inputs.is_god,
                estate_staff: $inputs.estate_staff,
                permissions: $inputs.permissions,
                bypass_value: $inputs.bypass_value,
                group_powers: &|group| {
                    if group == $inputs.power_group {
                        $inputs.power_value
                    } else {
                        0
                    }
                },
                land_at: &no_land,
            }
        };
    }

    /// One parcel covering the region, with the test's own fields set: the
    /// cover builder owns the row, `replaced` swaps the copy the selection and
    /// the decision read.
    fn test_map(setup: impl FnOnce(&mut Parcel)) -> ParcelMap {
        let map = crate::parcels::test_parcel_cover(uuid(0xa1), 0);
        let mut parcel = map.parcels()[0].clone();
        parcel.id = uuid(0xc1);
        setup(&mut parcel);
        map.replaced(parcel.local_id, parcel)
            .expect("the row swaps")
    }

    /// [`returns_for`] over the test map's single parcel: every candidate sits
    /// on it, the membership the frame's position read answers.
    fn returns_for_test(
        map: &ParcelMap,
        return_type: u32,
        candidates: &[ReturnCandidate],
        owners: &[Uuid],
    ) -> Vec<(Uuid, Vec<ReturnCandidate>)> {
        let parcel = map.parcels()[0].clone();
        returns_for(map, &parcel, return_type, candidates, owners)
    }

    fn roots(group: &(Uuid, Vec<ReturnCandidate>)) -> Vec<u32> {
        group.1.iter().map(|object| object.root).collect()
    }

    #[test]
    fn the_owner_type_keeps_only_the_parcel_owns() {
        let map = test_map(|_parcel| {});
        let objects = vec![
            candidate(1, 0xa1, Uuid::nil()),
            candidate(2, 0xb1, Uuid::nil()),
        ];
        let groups = returns_for_test(&map, RETURN_TYPE_OWNER, &objects, &[]);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].0, uuid(0xa1));
        assert_eq!(roots(&groups[0]), vec![1]);
    }

    #[test]
    fn the_group_type_skips_the_parcel_owns_and_needs_a_group() {
        let group = uuid(0xf1);
        let objects = vec![
            candidate(1, 0xa1, group),
            candidate(2, 0xb1, group),
            candidate(3, 0xb1, Uuid::nil()),
        ];
        let map = test_map(|parcel| parcel.group = group);
        let groups = returns_for_test(&map, RETURN_TYPE_GROUP, &objects, &[]);
        assert_eq!(groups.len(), 1);
        assert_eq!(
            roots(&groups[0]),
            vec![2],
            "the owner's own left under Owner"
        );

        // A parcel with no group answers nothing under this type (1935).
        let map = test_map(|_parcel| {});
        let groups = returns_for_test(&map, RETURN_TYPE_GROUP, &objects, &[]);
        assert!(groups.is_empty());
    }

    #[test]
    fn the_other_type_keeps_everyone_the_owner_and_group_rules_leave_out() {
        let group = uuid(0xf1);
        let objects = vec![
            candidate(1, 0xa1, Uuid::nil()),
            candidate(2, 0xb1, group),
            candidate(3, 0xb1, Uuid::nil()),
            candidate(4, 0xb1, uuid(0xf2)),
        ];
        let map = test_map(|parcel| parcel.group = group);
        let groups = returns_for_test(&map, RETURN_TYPE_OTHER, &objects, &[]);
        assert_eq!(groups.len(), 1);
        assert_eq!(roots(&groups[0]), vec![3, 4]);

        // With no group on the parcel the `IsZero()` escape (1955-1956) drops
        // the group half of the test entirely: every object but the parcel
        // owner's leaves, group-set ones included.
        let map = test_map(|_parcel| {});
        let groups = returns_for_test(&map, RETURN_TYPE_OTHER, &objects, &[]);
        assert_eq!(roots(&groups[0]), vec![2, 3, 4]);
    }

    #[test]
    fn the_list_type_keeps_the_packet_owners() {
        let map = test_map(|_parcel| {});
        let owners = vec![uuid(0xb1)];
        let objects = vec![
            candidate(1, 0xa1, Uuid::nil()),
            candidate(2, 0xb1, Uuid::nil()),
            candidate(3, 0xb1, Uuid::nil()),
            candidate(4, 0xc1, Uuid::nil()),
        ];
        let groups = returns_for_test(&map, RETURN_TYPE_LIST, &objects, &owners);
        assert_eq!(groups.len(), 1);
        assert_eq!(roots(&groups[0]), vec![2, 3]);
    }

    #[test]
    fn a_candidate_over_another_parcel_is_not_the_parcel_s() {
        // The `primsOverMe` membership: the parcel under the position. The
        // cover builder's region is 256 m across, so a candidate at 300 m sits
        // over no parcel and never leaves through any type.
        let map = test_map(|_parcel| {});
        let mut object = candidate(1, 0xa1, Uuid::nil());
        object.position = [300.0, 128.0, 25.0];
        let groups = returns_for_test(&map, RETURN_TYPE_OWNER, &[object], &[]);
        assert!(groups.is_empty());
    }

    #[test]
    fn an_unnamed_type_selects_nothing() {
        let map = test_map(|_parcel| {});
        let objects = vec![candidate(1, 0xa1, Uuid::nil())];
        for return_type in [
            RETURN_TYPE_NONE,
            RETURN_TYPE_SELL,
            RETURN_TYPE_SPECIFIC,
            3,
            99,
        ] {
            assert!(
                returns_for_test(&map, return_type, &objects, &[]).is_empty(),
                "return type {return_type} names no branch"
            );
        }
    }

    #[test]
    fn the_grouping_keeps_first_seen_owner_order_and_collapses_repeats() {
        let objects = vec![
            candidate(1, 0xb1, Uuid::nil()),
            candidate(2, 0xa1, Uuid::nil()),
            candidate(3, 0xb1, Uuid::nil()),
            candidate(1, 0xb1, Uuid::nil()),
        ];
        let groups = group_by_owner(&objects);
        assert_eq!(
            groups.iter().map(|(owner, _)| *owner).collect::<Vec<_>>(),
            vec![uuid(0xb1), uuid(0xa1)]
        );
        assert_eq!(roots(&groups[0]), vec![1, 3]);
        assert_eq!(roots(&groups[1]), vec![2]);
    }

    #[test]
    fn an_attachment_never_leaves_even_for_its_owner() {
        let inputs = Inputs {
            agent: uuid(0xa1),
            ..Default::default()
        };
        let ctx = context!(&inputs);
        let mut objects = vec![ReturnCandidate {
            attachment: true,
            ..candidate(1, 0xa1, Uuid::nil())
        }];
        assert!(!can_return_objects(&ctx, None, &mut objects), "1700-1704");
        assert!(objects.is_empty());
        // The privileged route answers the same: the attachment test runs first.
        let inputs = Inputs {
            is_god: true,
            ..inputs
        };
        let ctx = context!(&inputs);
        let mut objects = vec![ReturnCandidate {
            attachment: true,
            ..candidate(1, 0xa1, Uuid::nil())
        }];
        assert!(!can_return_objects(&ctx, None, &mut objects));
    }

    #[test]
    fn the_owner_and_the_privileged_leave_their_objects_on_any_land() {
        let land = ReturnParcel {
            owner: uuid(0xa1),
            group: Uuid::nil(),
            group_owned: false,
        };
        // The object's own owner (1706-1707), over land he does not own.
        let inputs = Inputs {
            agent: uuid(0xb1),
            ..Default::default()
        };
        let ctx = context!(&inputs);
        let mut objects = vec![candidate(1, 0xb1, Uuid::nil())];
        assert!(can_return_objects(&ctx, Some(land), &mut objects));

        // The parcel owner (1734-1735), a stranger to the objects.
        let inputs = Inputs {
            agent: uuid(0xa1),
            ..Default::default()
        };
        let ctx = context!(&inputs);
        let mut objects = vec![candidate(1, 0xb1, Uuid::nil())];
        assert!(can_return_objects(&ctx, Some(land), &mut objects));

        // A god and an estate manager are privileged (1692): they leave
        // anyone's object on anyone's land.
        for privileged in [true, false] {
            let inputs = Inputs {
                agent: uuid(0xb1),
                is_god: privileged,
                estate_staff: !privileged,
                ..Default::default()
            };
            let ctx = context!(&inputs);
            let mut objects = vec![candidate(1, 0xc1, Uuid::nil())];
            assert!(
                can_return_objects(&ctx, Some(land), &mut objects),
                "is_god {privileged}"
            );
        }
    }

    #[test]
    fn over_no_land_nothing_leaves() {
        let inputs = Inputs::default();
        let ctx = context!(&inputs);
        // No parcel argument and no parcel under the position (1725-1729).
        let mut objects = vec![candidate(1, 0xc1, Uuid::nil())];
        assert!(!can_return_objects(&ctx, None, &mut objects));
        // The parcel argument answers even where the position resolves to none
        // — the parcel branch hands the parcel every candidate sits on.
        let land = ReturnParcel {
            owner: uuid(0xa1),
            group: Uuid::nil(),
            group_owned: false,
        };
        let mut objects = vec![candidate(1, 0xc1, Uuid::nil())];
        assert!(
            !can_return_objects(&ctx, Some(land), &mut objects),
            "1778-1780"
        );
    }

    #[test]
    fn non_group_land_leaves_only_the_privileged_and_the_owner() {
        let land = ReturnParcel {
            owner: uuid(0xa1),
            group: uuid(0xf1),
            group_owned: false,
        };
        let inputs = Inputs::default();
        let ctx = context!(&inputs);
        let mut objects = vec![candidate(1, 0xc1, Uuid::nil())];
        assert!(
            !can_return_objects(&ctx, Some(land), &mut objects),
            "1778-1780"
        );
    }

    #[test]
    fn the_group_land_sequence_needs_membership_and_its_own_bits() {
        let group = uuid(0xf1);
        let land = ReturnParcel {
            owner: group,
            group,
            group_owned: true,
        };
        let deeded = || candidate(1, 0xf1, group); // the land's group deeded it
        let set = || candidate(2, 0xc1, group); // a stranger's, set to the group
        let plain = || candidate(3, 0xc1, uuid(0xf2)); // a stranger's, neither

        // No membership: powers 0 (1741-1748).
        let inputs = Inputs::default();
        let ctx = context!(&inputs);
        for object in [deeded(), set(), plain()] {
            let mut objects = vec![object];
            assert!(!can_return_objects(&ctx, Some(land), &mut objects));
        }

        // A member with the group-owned bit leaves the deeded object (1750-1756)
        // — and, under the section 5 answer to question 14, the pin's
        // `ReturnNonGroup` requirement (TB222's 1766-1770) does not join it.
        let inputs = Inputs {
            power_group: group,
            power_value: POWER_RETURN_GROUP_OWNED,
            ..Default::default()
        };
        let ctx = context!(&inputs);
        let mut objects = vec![deeded()];
        assert!(can_return_objects(&ctx, Some(land), &mut objects));
        let mut objects = vec![set(), plain()];
        assert!(!can_return_objects(&ctx, Some(land), &mut objects));

        // The group-set bit leaves the set object (1758-1764), same answer.
        let inputs = Inputs {
            power_group: group,
            power_value: POWER_RETURN_GROUP_SET,
            ..Default::default()
        };
        let ctx = context!(&inputs);
        let mut objects = vec![set()];
        assert!(can_return_objects(&ctx, Some(land), &mut objects));
        let mut objects = vec![deeded(), plain()];
        assert!(!can_return_objects(&ctx, Some(land), &mut objects));

        // The non-group bit leaves the object that is neither (1766-1770),
        // the one check the section 5 answer keeps.
        let inputs = Inputs {
            power_group: group,
            power_value: POWER_RETURN_NON_GROUP,
            ..Default::default()
        };
        let ctx = context!(&inputs);
        let mut objects = vec![plain()];
        assert!(can_return_objects(&ctx, Some(land), &mut objects));
        let mut objects = vec![deeded(), set()];
        assert!(!can_return_objects(&ctx, Some(land), &mut objects));

        // Every bit at once leaves all three.
        let inputs = Inputs {
            power_group: group,
            power_value: POWER_RETURN_GROUP_OWNED | POWER_RETURN_GROUP_SET | POWER_RETURN_NON_GROUP,
            ..Default::default()
        };
        let ctx = context!(&inputs);
        let mut objects = vec![deeded(), set(), plain()];
        assert!(can_return_objects(&ctx, Some(land), &mut objects));
        assert_eq!(objects.len(), 3);
    }

    #[test]
    fn the_decision_narrows_the_list_in_place() {
        // The pin mutates the caller's list (`objects.Remove`) and the callers
        // return what survives: one group-deeded object out of a three-object
        // list leaves the other two when only the group-owned bit is set.
        let group = uuid(0xf1);
        let land = ReturnParcel {
            owner: group,
            group,
            group_owned: true,
        };
        let inputs = Inputs {
            power_group: group,
            power_value: POWER_RETURN_GROUP_OWNED,
            ..Default::default()
        };
        let ctx = context!(&inputs);
        let mut objects = vec![
            candidate(1, 0xf1, group),
            candidate(2, 0xc1, uuid(0xf2)),
            candidate(3, 0xc1, uuid(0xf2)),
        ];
        assert!(can_return_objects(&ctx, Some(land), &mut objects));
        assert_eq!(objects.iter().map(|o| o.root).collect::<Vec<_>>(), vec![1]);
    }

    #[test]
    fn the_modes_answer_before_any_rule() {
        let land = ReturnParcel {
            owner: uuid(0xa1),
            group: Uuid::nil(),
            group_owned: false,
        };
        // No module registered: the dispatcher answers true (582-604).
        let inputs = Inputs {
            permissions: PermissionMode::NoModule,
            ..Default::default()
        };
        let ctx = context!(&inputs);
        let mut objects = vec![candidate(1, 0xb1, Uuid::nil())];
        assert!(can_return_objects(&ctx, Some(land), &mut objects));
        // Bypass answers the console's forced value (1687), whichever it holds.
        for bypass_value in [true, false] {
            let inputs = Inputs {
                permissions: PermissionMode::Bypass,
                bypass_value,
                ..Default::default()
            };
            let ctx = context!(&inputs);
            let mut objects = vec![candidate(1, 0xb1, Uuid::nil())];
            assert_eq!(
                can_return_objects(&ctx, Some(land), &mut objects),
                bypass_value
            );
        }
    }

    #[test]
    fn the_land_null_path_resolves_the_parcel_under_each_object() {
        // The `LocalID == -1` branch passes no parcel (2043), so every object
        // resolves the parcel under its own position (1718-1722).
        let land_at = |position: [f32; 3]| -> Option<ReturnParcel> {
            (position[0] < 200.0).then(|| ReturnParcel {
                owner: uuid(0xa1),
                group: Uuid::nil(),
                group_owned: false,
            })
        };
        let on_land = candidate(1, 0xc1, Uuid::nil());
        let mut off_land = candidate(2, 0xc1, Uuid::nil());
        off_land.position = [300.0, 300.0, 25.0];

        // The land's owner leaves everything over his land (1734-1735); the
        // object over no land never leaves (1725-1729).
        let inputs = Inputs {
            agent: uuid(0xa1),
            ..Default::default()
        };
        let ctx = ReturnContext {
            agent: inputs.agent,
            is_god: inputs.is_god,
            estate_staff: inputs.estate_staff,
            permissions: inputs.permissions,
            bypass_value: inputs.bypass_value,
            group_powers: &|group| {
                if group == inputs.power_group {
                    inputs.power_value
                } else {
                    0
                }
            },
            land_at: &land_at,
        };
        let mut objects = vec![on_land.clone(), off_land.clone()];
        assert!(can_return_objects(&ctx, None, &mut objects));
        assert_eq!(
            objects.iter().map(|object| object.root).collect::<Vec<_>>(),
            vec![1]
        );

        // A stranger leaves nothing here: the object over the land fails
        // 1778-1780 and the one over no land fails 1725-1729.
        let inputs = Inputs::default();
        let ctx = ReturnContext {
            agent: inputs.agent,
            is_god: inputs.is_god,
            estate_staff: inputs.estate_staff,
            permissions: inputs.permissions,
            bypass_value: inputs.bypass_value,
            group_powers: &|group| {
                if group == inputs.power_group {
                    inputs.power_value
                } else {
                    0
                }
            },
            land_at: &land_at,
        };
        let mut objects = vec![on_land, off_land];
        assert!(!can_return_objects(&ctx, None, &mut objects));
        assert!(objects.is_empty());
    }

    // ---- The oracle fixture replay (Q657) ----
    //
    // [tools/return-oracle](../../../../tools/return-oracle/README.md) records
    // the pin's `ReturnObjectsInParcel` over a real scene graph, the real
    // `primsOverMe` maintenance and the real permissions module: the sets that
    // reach `Scene.returnObjects`, the pin's own god resolution and the
    // exception a refused specific return throws while logging (TB356). The
    // replay runs the same cases through [`returns_for`], [`group_by_owner`]
    // and [`can_return_objects`] and compares the canonical forms; the four
    // group-land cases the section 5 answer to question 14 changes assert
    // Ferroan's outcome beside the pin's recording.

    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Fixture {
        cases: Vec<Case>,
    }

    #[derive(Deserialize)]
    struct Case {
        input: Input,
        expected: Expected,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Input {
        name: String,
        #[serde(default)]
        actor_owns_land: bool,
        #[serde(default)]
        actor_is_group_member: bool,
        #[serde(default)]
        powers: u64,
        #[serde(default)]
        actor_is_estate_manager: bool,
        #[serde(default)]
        actor_is_estate_owner: bool,
        /// The account level the oracle's user-account service answers, which
        /// the pin's presence folds into `IsGod`; the replay feeds the
        /// presence's own recorded god flag instead of re-deriving that rule,
        /// so the mirror key stays unread here.
        #[serde(default)]
        #[allow(dead_code)]
        user_level: u32,
        #[serde(default)]
        no_permissions_module: bool,
        land_has_group: bool,
        #[serde(default)]
        land_group_owned: bool,
        #[serde(default, deserialize_with = "null_or_seq")]
        objects: Vec<ObjectSpec>,
        return_type: u32,
        local_id: i32,
        #[serde(default, deserialize_with = "null_or_seq")]
        owner_tags: Vec<String>,
        #[serde(default, deserialize_with = "null_or_seq")]
        task_tags: Vec<String>,
        settings: Settings,
    }

    /// The fixture writes a JSON null for an absent list; the replay reads it
    /// as the empty list the case means.
    fn null_or_seq<'de, T, D>(deserializer: D) -> Result<Vec<T>, D::Error>
    where
        T: Deserialize<'de>,
        D: serde::Deserializer<'de>,
    {
        Ok(Option::<Vec<T>>::deserialize(deserializer)?.unwrap_or_default())
    }

    /// The settings keys keep their snake_case names: the fixture's C# record
    /// names them after the INI keys they install, and the camelCase policy
    /// lowercases a first character only, never a snake_case name's underscores.
    #[derive(Deserialize)]
    struct Settings {
        serverside_object_permissions: bool,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct ObjectSpec {
        tag: String,
        owner: String,
        #[serde(default)]
        group: Option<String>,
        #[serde(default)]
        attachment: bool,
        #[serde(default)]
        off_parcel: bool,
        /// The oracle links one extra part to this box, the way a viewer's
        /// link would. The replay's candidates are roots only and the
        /// child's uuid never resolves to a candidate — the pin's task
        /// lookup answers null for it exactly as it does for an unknown id
        /// (docs/found/Q657.md) — so the flag records the pin's side of the
        /// case and nothing reads it here.
        #[serde(default)]
        #[allow(dead_code)]
        child: bool,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Expected {
        calls: Vec<Vec<String>>,
        resolved_god: bool,
        /// The exception the pin's handler threw while logging a refusal
        /// (TB356); Ferroan logs the count and the owner key instead, so the
        /// replay asserts the calls and leaves the throw to
        /// [docs/found/Q657.md](../../../../docs/found/Q657.md).
        #[allow(dead_code)]
        thrown: Option<String>,
    }

    /// The fixture's identity uuids, the same constants the oracle writes.
    fn fixture_identity(tag: &str) -> Uuid {
        match tag {
            "agent" => fixture_uuid(1),
            "landOwner" => fixture_uuid(2),
            "stranger" => fixture_uuid(3),
            "group" => fixture_uuid(4),
            "other" => fixture_uuid(5),
            "zero" => Uuid::nil(),
            other => panic!("the fixture names an unknown identity {other}"),
        }
    }

    /// The fixed uuid the oracle assigns each box tag (`BoxUuid`).
    fn fixture_box(tag: &str) -> Uuid {
        match tag {
            "agent" => fixture_uuid(0x41),
            "land" => fixture_uuid(0x42),
            "stranger" => fixture_uuid(0x43),
            "deeded" => fixture_uuid(0x44),
            "set" => fixture_uuid(0x45),
            "plain" => fixture_uuid(0x46),
            "attach" => fixture_uuid(0x47),
            "off" => fixture_uuid(0x48),
            "offown" => fixture_uuid(0x49),
            "ownset" => fixture_uuid(0x4A),
            other => panic!("the fixture names an unknown box {other}"),
        }
    }

    /// One of the fixture's uuids in its `00000000-0000-4000-8000-…` block.
    fn fixture_uuid(low: u128) -> Uuid {
        Uuid::from_u128(0x0000_0000_0000_4000_8000_0000_0000_0000 | low)
    }

    /// The cases where Ferroan's outcome diverges from the pin's recording:
    /// the four the section 5 answer to question 14 changes — the pin's
    /// sequence stacks all three bits on the group-carrying boxes (TB222),
    /// and Ferroan asks each box's own bit alone; the neither box still needs
    /// `ReturnNonGroup`, as the answer keeps it, so the third case's plain box
    /// leaves in neither recording — and the refusal-first case, where the
    /// pin's refusal log throws (TB356) before the iteration reaches the
    /// actor's own box while Ferroan logs the refusal and the later list
    /// leaves. The fixture records the pin's outcome — empty for all five;
    /// these are Ferroan's sets, asserted beside it (docs/found/Q657.md).
    const DIVERGENT: &[(&str, &[&[&str]])] = &[
        ("group-land-group-owned-bit", &[&["deeded"]]),
        ("group-land-group-set-bit", &[&["set"]]),
        (
            "group-land-owned-and-set-without-nongroup",
            &[&["deeded"], &["set"]],
        ),
        ("minus-one-group-land-deeded", &[&["deeded"]]),
        ("minus-one-refused-then-kept", &[&["agent"]]),
    ];

    #[test]
    fn the_return_fixture_replays_the_pin_s_selection_and_decision() {
        let fixture: Fixture = serde_json::from_str(include_str!(
            "../../../../fixtures/return/observations.json"
        ))
        .unwrap();
        assert_eq!(fixture.cases.len(), 51);
        for case in &fixture.cases {
            let observed = observe(&case.input, &case.expected);
            let name = &case.input.name;
            match DIVERGENT.iter().find(|(divergent, _)| *divergent == name) {
                Some((_, boxes)) => {
                    let mut ferroan: Vec<Vec<String>> = boxes
                        .iter()
                        .map(|call| {
                            let mut texts: Vec<String> = call
                                .iter()
                                .map(|tag| fixture_box(tag).to_string())
                                .collect();
                            texts.sort();
                            texts
                        })
                        .collect();
                    ferroan.sort_by_key(|call| call.join(","));
                    assert_eq!(observed, ferroan, "{name}: Ferroan's outcome");
                    assert_ne!(
                        case.expected.calls, observed,
                        "{name}: the pin's recording differs, or the case stopped diverging"
                    );
                }
                None => assert_eq!(observed, case.expected.calls, "{name}"),
            }
        }
    }

    /// One case through the selection and the decision: the sets that would
    /// reach `Scene.returnObjects`, canonical the way the oracle records
    /// them — the box uuids inside one call sorted, the calls sorted among
    /// themselves.
    fn observe(input: &Input, expected: &Expected) -> Vec<Vec<String>> {
        let agent = fixture_identity("agent");
        let group = fixture_identity("group");
        let map = crate::parcels::test_parcel_cover(fixture_identity("landOwner"), 0);
        let mut parcel = map.parcels()[0].clone();
        parcel.owner = if input.land_group_owned {
            group
        } else if input.actor_owns_land {
            agent
        } else {
            fixture_identity("landOwner")
        };
        parcel.group = if input.land_has_group {
            group
        } else {
            Uuid::nil()
        };
        parcel.group_owned = input.land_group_owned;
        let map = map.replaced(parcel.local_id, parcel).unwrap();

        // The boxes: one candidate per spec, the root its index plus one, the
        // fixed box uuid beside it, at the oracle's own positions.
        let mut candidates = Vec::new();
        let mut boxes: Vec<(u32, Uuid)> = Vec::new();
        for (index, spec) in input.objects.iter().enumerate() {
            let root = index as u32 + 1;
            candidates.push(ReturnCandidate {
                root,
                owner: fixture_identity(&spec.owner),
                group: spec
                    .group
                    .as_deref()
                    .map(fixture_identity)
                    .unwrap_or_else(Uuid::nil),
                position: if spec.off_parcel {
                    [300.0, 300.0, 25.0]
                } else {
                    [32.0, 40.0, 22.0]
                },
                attachment: spec.attachment,
            });
            boxes.push((root, fixture_box(&spec.tag)));
        }

        let mode = if input.no_permissions_module {
            PermissionMode::NoModule
        } else if !input.settings.serverside_object_permissions {
            PermissionMode::Bypass
        } else {
            PermissionMode::Enforce
        };
        let estate_staff = input.actor_is_estate_manager || input.actor_is_estate_owner;
        let member = input.actor_is_group_member;
        let powers = input.powers;
        let ctx = ReturnContext {
            agent,
            // The pin's own resolution of the actor's god level, recorded
            // beside the calls: the replay feeds it in instead of
            // re-deriving the god rules the permissions oracle already pins.
            is_god: expected.resolved_god,
            estate_staff,
            permissions: mode,
            bypass_value: true,
            group_powers: &|land_group| {
                if member && land_group == group {
                    powers
                } else {
                    0
                }
            },
            land_at: &|position| {
                map.at_metres(position[0], position[1])
                    .map(ReturnParcel::from_parcel)
            },
        };

        let mut calls: Vec<Vec<String>> = Vec::new();
        if input.local_id != -1 {
            // An unknown parcel answers nothing (1998-2003).
            if let Some(parcel) = map.by_local_id(input.local_id).cloned() {
                let owners: Vec<Uuid> = input
                    .owner_tags
                    .iter()
                    .map(|tag| fixture_identity(tag))
                    .collect();
                let groups = returns_for(&map, &parcel, input.return_type, &candidates, &owners);
                for (_owner, list) in groups {
                    let mut objects = list;
                    if can_return_objects(
                        &ctx,
                        Some(ReturnParcel::from_parcel(&parcel)),
                        &mut objects,
                    ) {
                        calls.push(leaving(&objects, &boxes));
                    }
                }
            }
        } else if input.return_type == RETURN_TYPE_SPECIFIC {
            // The task ids resolve to the fixture's boxes; an unknown one —
            // and a link child's uuid (`agentChild`), which the pin's entity
            // map holds no part for — the pin logs and skips (2019-2035).
            let mut resolved = Vec::new();
            for tag in &input.task_tags {
                if let Some(index) = input.objects.iter().position(|spec| &spec.tag == tag) {
                    resolved.push(candidates[index].clone());
                }
            }
            for (_owner, list) in group_by_owner(&resolved) {
                let mut objects = list;
                if can_return_objects(&ctx, None, &mut objects) {
                    calls.push(leaving(&objects, &boxes));
                }
            }
        }
        calls.sort_by_key(|call| call.join(","));
        calls
    }

    /// The survivors of one call: their fixed box uuids as text, sorted the
    /// way the oracle canonicalizes them.
    fn leaving(objects: &[ReturnCandidate], boxes: &[(u32, Uuid)]) -> Vec<String> {
        let mut texts: Vec<String> = objects
            .iter()
            .map(|object| {
                boxes
                    .iter()
                    .find(|(root, _)| *root == object.root)
                    .map(|(_, uuid)| uuid.to_string())
                    .expect("every candidate carries its box uuid")
            })
            .collect();
        texts.sort();
        texts
    }
}
