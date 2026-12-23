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
//     (ClientOnParcelAbandonRequest 1750-1772, ClientOnParcelReclaim
//       1774-1799, ClientOnParcelDeedToGroup 1884-1901)
//   Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs
//     (DeedToGroup 772-784, SendLandUpdateToAvatars 1028-1052)
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//     (IsGroupMember 530-544, GenericParcelOwnerPermission 1138-1153,
//       CanAbandonParcel 1157-1163, CanReclaimParcel 1165-1171,
//       CanDeedParcel 1173-1196)
//   Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs
//     (CanAbandonParcel 974-987, CanReclaimParcel 989-1001, CanDeedParcel
//       1003-1015)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// ParcelFlags, GroupPowers follow OpenMetaverse at
// libopenmetaverse a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b (NuGet
// UtopiaSkye.OpenMetaverse 1.2.9), read out of the assembly, not from a viewer.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The three ownership handlers: abandon, reclaim and deed.
//!
//! The UDP `ParcelRelease` (212), `ParcelReclaim` (208) and
//! `ParcelDeedToGroup` (207) packets reach [`abandon`], [`reclaim`] and
//! [`deed`] through the pin's `LLClientView` handlers (10963-10973,
//! 12126-12133). Each gates the actor with the pin's permission rules, then
//! copies the parcel and writes the handler's fields; nothing here stores or
//! sends: the caller stores the returned parcel and makes the sends
//! `ClientOnParcelAbandonRequest`, `ClientOnParcelReclaim` and
//! `ClientOnParcelDeedToGroup` make — `ForEachClient(SendParcelOverlay)`
//! (1769, 1796, 1899) and `LandObject.SendLandUpdateToAvatars` (1028-1052),
//! whose audience differs from the edit wrapper's where a root stands over no
//! parcel (docs/found/Q746.md).
//!
//! A refused gate is the pin's silent return: `None`, no store and no send.
//! `DeedToGroup`'s `TriggerParcelPrimCountUpdate` (783) has no Ferroan
//! counterpart to fire — the frame computes the prim tally per send.

use uuid::Uuid;

use crate::client_flags::PermissionMode;

use super::Parcel;

/// `ParcelFlags` (OpenMetaverse `ParcelFlags`). Only the bits the three
/// handlers clear are listed; [`super::edit`] keeps the bits the edit names.
pub mod flags {
    pub const FOR_SALE: u32 = 4;
    pub const FOR_SALE_OBJECTS: u32 = 128;
    pub const SHOW_DIRECTORY: u32 = 4096;
    pub const SELL_PARCEL_OBJECTS: u32 = 65536;
}

/// `GroupPowers` (OpenMetaverse `GroupPowers`), the two powers the gates ask
/// for.
pub mod powers {
    /// `GroupPowers.LandDeed`, the power `CanDeedParcel` (1192) asks of the
    /// deeding agent's own group powers.
    pub const LAND_DEED: u64 = 4096;
    /// `GroupPowers.LandRelease`, the power `CanAbandonParcel` (1162) asks of
    /// a group member on a group-owned parcel.
    pub const LAND_RELEASE: u64 = 8192;
}

/// `Flags &= ~(uint)(ParcelFlags.ForSale | ParcelFlags.ForSaleObjects |
/// ParcelFlags.SellParcelObjects | ParcelFlags.ShowDirectory)` — the one mask
/// all three operations clear (1766, 1794, LandObject.cs 780). The sale
/// price, the authorised buyer and the claim date are separate fields the
/// handlers write or leave; only abandon and reclaim zero the first two.
fn sale_bits_off(flags: u32) -> u32 {
    flags
        & !(flags::FOR_SALE
            | flags::FOR_SALE_OBJECTS
            | flags::SELL_PARCEL_OBJECTS
            | flags::SHOW_DIRECTORY)
}

/// The region's answers to the pin's permission, estate and presence
/// questions for the three operations.
///
/// Every field is a named C# call; the doc on each names it and its line.
pub struct OwnershipContext<'a> {
    /// `remote_client.AgentId`.
    pub agent: Uuid,
    /// `PermissionsModule.IsGroupMember` (530-544) for the abandon and
    /// reclaim gates and `LLClientView.GetGroupPowers` (8474-8481) for the
    /// deed gate both read the actor's group memberships. This answers them
    /// for the actor: `None` is no membership, which is also what
    /// `GroupsModule is null` (532-533) answers for `IsGroupMember` and what
    /// an absent cache entry answers for `GetGroupPowers` (0 powers).
    pub memberships: &'a dyn Fn(Uuid) -> Option<u64>,
    /// `PermissionsModule.IsAdministrator(agent)` (617-631), the rule the
    /// region installs from `StaffGate`. Every gate here asks about the actor,
    /// so the answer is folded once by the caller. Under bypass and with no
    /// module the mode below answers in its place (the gates never reach
    /// this field).
    pub administrator: bool,
    /// The permissions module's mode, which the region folds from
    /// `StaffPermissions`. With server-side object permissions off the module
    /// answers `m_bypassPermissionsValue` (true, the initializer at
    /// PermissionsModule.cs 81-82; the console's setter is not ported) before
    /// any rule in the three `Can*Parcel` gates (1160, 1168, 1176); with no
    /// `DefaultPermissionsModule` registered the handler-less
    /// `Scene.Permissions` answers true in all three (974-987, 989-1001,
    /// 1003-1015). [`PermissionMode::Enforce`] keeps the folded rules.
    pub permissions: PermissionMode,
    /// `EstateSettings.IsEstateManagerOrOwner(agent)` (376-379), read by
    /// `PermissionsModule.IsEstateManager` (674-681) in
    /// `GenericParcelOwnerPermission` (1146-1147). Only the reclaim gate
    /// passes `allowEstateManager` (1170); the abandon gate passes false
    /// (1162), so a manager who is not the parcel owner or an administrator
    /// is refused an abandon and admitted a reclaim.
    pub estate_staff: bool,
    /// `m_scene.GetScenePresence(agent)` (1187-1189): the deeding agent has a
    /// presence in the scene. `CanDeedParcel` refuses a null one before it
    /// reads the agent's group powers; the other two gates never look for a
    /// presence.
    pub present: bool,
    /// `RegionInfo.EstateSettings.EstateOwner` (1761, 1785): the owner an
    /// abandoned or reclaimed parcel returns to.
    pub estate_owner: Uuid,
}

/// `PermissionsModule.CanAbandonParcel` (1157-1163): the bypass answer, then
/// the generic parcel-owner rule with `GroupPowers.LandRelease` and
/// `allowEstateManager` false.
pub fn can_abandon(ctx: &OwnershipContext<'_>, parcel: &Parcel) -> bool {
    // Under bypass the module answers `m_bypassPermissionsValue` before any
    // rule (1160), and with no module registered the handler-less
    // `Scene.Permissions.CanAbandonParcel` (974-987) answers true.
    if !matches!(ctx.permissions, PermissionMode::Enforce) {
        return true;
    }
    generic_parcel_owner_permission(ctx, parcel, powers::LAND_RELEASE, false)
}

/// `PermissionsModule.CanReclaimParcel` (1165-1171): the bypass answer, then
/// the generic rule with no power asked and `allowEstateManager` true (1170)
/// — any membership answers, so an estate manager may reclaim what the same
/// manager may not abandon.
pub fn can_reclaim(ctx: &OwnershipContext<'_>, parcel: &Parcel) -> bool {
    if !matches!(ctx.permissions, PermissionMode::Enforce) {
        return true;
    }
    generic_parcel_owner_permission(ctx, parcel, 0, true)
}

/// `PermissionsModule.CanDeedParcel` (1173-1196): the bypass answer, then the
/// parcel's own group, the administrator, the owner-only rule (1184, "Only
/// the owner can deed!") and the deeding agent's `LandDeed` power in the
/// parcel's group (1192), read through a presence (1187-1191).
pub fn can_deed(ctx: &OwnershipContext<'_>, parcel: &Parcel) -> bool {
    if !matches!(ctx.permissions, PermissionMode::Enforce) {
        return true;
    }
    if parcel.group.is_nil() {
        return false;
    }
    if ctx.administrator {
        return true;
    }
    if parcel.owner != ctx.agent {
        return false;
    }
    if !ctx.present {
        return false;
    }
    // `client.GetGroupPowers(parcel.LandData.GroupID) & LandDeed == 0`
    // (1192-1193): an absent cache entry answers 0 powers, as `None` does
    // here.
    match (ctx.memberships)(parcel.group) {
        None => false,
        Some(held) => held & powers::LAND_DEED != 0,
    }
}

/// `PermissionsModule.GenericParcelOwnerPermission` (1138-1153): the parcel
/// owner, then a group member holding `group_powers` on a group-owned parcel,
/// then the estate manager when allowed, then the administrator.
fn generic_parcel_owner_permission(
    ctx: &OwnershipContext<'_>,
    parcel: &Parcel,
    group_powers: u64,
    allow_estate_manager: bool,
) -> bool {
    if parcel.owner == ctx.agent {
        return true;
    }
    if parcel.group_owned && is_group_member(ctx, parcel.group, group_powers) {
        return true;
    }
    if allow_estate_manager && ctx.estate_staff {
        return true;
    }
    ctx.administrator
}

/// `PermissionsModule.IsGroupMember` (530-544), the same fold
/// [`super::edit`] makes for the edit's powers: `powers` of 0 asks for no
/// power and any membership answers; otherwise the held powers must carry
/// every asked bit.
fn is_group_member(ctx: &OwnershipContext<'_>, group: Uuid, powers: u64) -> bool {
    match (ctx.memberships)(group) {
        None => false,
        Some(held) => (held != 0 && powers == 0) || (held & powers) == powers,
    }
}

/// `ClientOnParcelAbandonRequest` (1750-1772) behind its gate (1759): the
/// parcel returns to the estate owner, the group goes, the sale fields clear
/// and the four bits come off (1761-1766). `None` is the pin's silent
/// return, on a missing parcel (1755-1756, the caller's lookup) or a refused
/// gate; the caller stores and sends what this returns.
pub fn abandon(current: &Parcel, ctx: &OwnershipContext<'_>) -> Option<Parcel> {
    if !can_abandon(ctx, current) {
        return None;
    }
    let mut next = current.clone();
    next.owner = ctx.estate_owner;
    next.group = Uuid::nil();
    next.group_owned = false;
    next.sale_price = 0;
    next.auth_buyer = Uuid::nil();
    next.flags = sale_bits_off(next.flags);
    Some(next)
}

/// `ClientOnParcelReclaim` (1774-1799) behind its gate (1783): the abandon
/// reset plus the claim time (1786, `Util.UnixTimeSinceEpoch`) and the three
/// avatar fields back on (1791-1793). `now` is the caller's unix seconds.
pub fn reclaim(current: &Parcel, ctx: &OwnershipContext<'_>, now: i32) -> Option<Parcel> {
    if !can_reclaim(ctx, current) {
        return None;
    }
    let mut next = current.clone();
    next.owner = ctx.estate_owner;
    next.claim_date = now;
    next.group = Uuid::nil();
    next.group_owned = false;
    next.sale_price = 0;
    next.auth_buyer = Uuid::nil();
    next.see_avs = true;
    next.any_av_sounds = true;
    next.group_av_sounds = true;
    next.flags = sale_bits_off(next.flags);
    Some(next)
}

/// `ClientOnParcelDeedToGroup` (1884-1901) into `LandObject.DeedToGroup`
/// (772-784): the parcel may only go to the group it already names (1894,
/// checked before the gate), and the deed puts the group as both owner and
/// group and marks the parcel group-owned (775-777). The sale price, the
/// authorised buyer and the claim date stay — `DeedToGroup` writes none of
/// them — and only the four bits come off (780). `None` is the pin's silent
/// return on a wrong or zero group (1894-1895) or a refused gate (1896-1897).
pub fn deed(current: &Parcel, ctx: &OwnershipContext<'_>, group: Uuid) -> Option<Parcel> {
    // CanDeedParcel checks the deed power in the parcel's group: the deed may
    // only go to that group (1893).
    if group.is_nil() || group != current.group {
        return None;
    }
    if !can_deed(ctx, current) {
        return None;
    }
    let mut next = current.clone();
    next.owner = group;
    next.group = group;
    next.group_owned = true;
    next.flags = sale_bits_off(next.flags);
    Some(next)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Arc;

    /// The estate owner the three operations return a parcel to.
    fn estate() -> Uuid {
        Uuid::from_u128(0xe5)
    }
    /// `00000000-0000-0000-0000-000000000001`: West's owner in
    /// `fixtures/regionstore/parcels.sql`.
    fn parcel_owner() -> Uuid {
        Uuid::from_u128(1)
    }
    /// `00000000-0000-0000-0000-000000000003`: West's group and East's owner.
    fn group() -> Uuid {
        Uuid::from_u128(3)
    }

    /// A parcel shaped like West in the region fixture: a group it belongs to
    /// but does not belong to the group, a sale price and an authorised buyer,
    /// the avatar fields a reclaim must turn on, and the four sale bits set
    /// beside keeper bits the operations must not touch.
    fn parcel(owner: Uuid) -> Parcel {
        let mut parcel = Parcel::estate_land(owner, 1_700_000_000);
        parcel.group = group();
        parcel.sale_price = 41;
        parcel.auth_buyer = Uuid::from_u128(6);
        parcel.see_avs = false;
        parcel.any_av_sounds = true;
        parcel.group_av_sounds = false;
        parcel.flags |= flags::FOR_SALE
            | flags::FOR_SALE_OBJECTS
            | flags::SHOW_DIRECTORY
            | flags::SELL_PARCEL_OBJECTS;
        parcel
    }

    /// A group-owned parcel: the owner is the group, as East is in the fixture.
    fn group_parcel() -> Parcel {
        let mut parcel = parcel(group());
        parcel.group_owned = true;
        parcel
    }

    fn context_for<'a>(
        agent: Uuid,
        memberships: &'a dyn Fn(Uuid) -> Option<u64>,
        administrator: bool,
        estate_staff: bool,
        present: bool,
    ) -> OwnershipContext<'a> {
        OwnershipContext {
            agent,
            memberships,
            administrator,
            permissions: PermissionMode::Enforce,
            estate_staff,
            present,
            estate_owner: estate(),
        }
    }

    /// The keeper bits [`parcel`] sets beside the four the operations clear.
    fn keeper_bits() -> u32 {
        Parcel::estate_land(Uuid::nil(), 0).flags
    }

    fn assert_sale_bits_off(parcel: &Parcel, case: &str) {
        assert_eq!(
            parcel.flags
                & (flags::FOR_SALE
                    | flags::FOR_SALE_OBJECTS
                    | flags::SHOW_DIRECTORY
                    | flags::SELL_PARCEL_OBJECTS),
            0,
            "{case}: the four sale bits are off"
        );
        assert_eq!(
            parcel.flags & keeper_bits(),
            keeper_bits(),
            "{case}: the keeper bits stay"
        );
    }

    /// The owner's abandon: the estate owner takes the parcel, the group goes,
    /// the sale fields clear, the four bits come off and everything else
    /// stays (1761-1766).
    #[test]
    fn an_abandon_returns_the_parcel_to_the_estate_owner() {
        let current = parcel(parcel_owner());
        let lookup = |group: Uuid| HashMap::<Uuid, u64>::new().get(&group).copied();
        let ctx = context_for(parcel_owner(), &lookup, false, false, true);

        let next = abandon(&current, &ctx).expect("the owner's abandon stores");
        assert_eq!(next.owner, estate(), "the estate owner takes it");
        assert!(next.group.is_nil(), "the group goes");
        assert!(!next.group_owned, "and it is no longer group-owned");
        assert_eq!(next.sale_price, 0, "the sale price clears");
        assert!(next.auth_buyer.is_nil(), "the authorised buyer clears");
        assert_sale_bits_off(&next, "abandon");
        assert_eq!(next.name, current.name, "the rest of the parcel stays");
        assert_eq!(next.id, current.id, "the rest of the parcel stays");
        assert_eq!(
            next.claim_date, current.claim_date,
            "abandon keeps the claim date"
        );
    }

    /// A stranger is refused (the owner rule fails), and so is an estate
    /// manager who is neither: `CanAbandonParcel` passes
    /// `allowEstateManager` false (1162), so the manager branch of
    /// `GenericParcelOwnerPermission` (1146-1147) never fires here.
    #[test]
    fn an_abandon_refuses_a_stranger_and_an_estate_manager() {
        let current = parcel(parcel_owner());
        let stranger = Uuid::from_u128(11);
        let manager = Uuid::from_u128(12);
        let lookup = |group: Uuid| HashMap::<Uuid, u64>::new().get(&group).copied();

        let ctx = context_for(stranger, &lookup, false, false, true);
        assert!(abandon(&current, &ctx).is_none(), "a stranger is refused");

        let ctx = context_for(manager, &lookup, false, true, true);
        assert!(
            abandon(&current, &ctx).is_none(),
            "an estate manager is refused an abandon"
        );
        // The same manager reclaims: the reclaim gate passes
        // `allowEstateManager` true (1170).
        assert!(
            reclaim(&current, &ctx, 1_795_674_348).is_some(),
            "and is admitted a reclaim"
        );
    }

    /// On a group-owned parcel a member holding `LandRelease` abandons
    /// (1143, 1162): the release power is asked, a lesser holding is not
    /// enough, and an administrator needs no membership at all.
    #[test]
    fn an_abandon_admits_the_release_power_on_a_group_parcel() {
        let current = group_parcel();
        let member = Uuid::from_u128(13);
        let admin = Uuid::from_u128(14);

        let mut held = HashMap::new();
        held.insert(group(), powers::LAND_RELEASE);
        let lookup = |group: Uuid| held.get(&group).copied();
        let ctx = context_for(member, &lookup, false, false, true);
        assert!(
            abandon(&current, &ctx).is_some(),
            "a member with LandRelease abandons a group-owned parcel"
        );

        let mut lesser = HashMap::new();
        lesser.insert(group(), 2);
        let lookup = |group: Uuid| lesser.get(&group).copied();
        let ctx = context_for(member, &lookup, false, false, true);
        assert!(
            abandon(&current, &ctx).is_none(),
            "a lesser holding is refused"
        );

        let empty = HashMap::<Uuid, u64>::new();
        let lookup = |group: Uuid| empty.get(&group).copied();
        let ctx = context_for(admin, &lookup, true, false, true);
        assert!(
            abandon(&current, &ctx).is_some(),
            "an administrator abandons without a membership"
        );
    }

    /// A group-owned parcel answers no membership for an agent the map does
    /// not carry (532-533 folds to `None`): the group branch of
    /// `GenericParcelOwnerPermission` (1143) then fails, and a stranger is
    /// refused an abandon however the parcel is grouped.
    #[test]
    fn an_abandon_needs_the_membership_the_map_carries() {
        let current = group_parcel();
        let empty = HashMap::<Uuid, u64>::new();
        let lookup = |group: Uuid| empty.get(&group).copied();
        let ctx = context_for(Uuid::from_u128(15), &lookup, false, false, true);
        assert!(
            abandon(&current, &ctx).is_none(),
            "no membership, no abandon on a group-owned parcel"
        );
    }

    /// The owner's reclaim: the abandon reset plus the claim time and the
    /// three avatar fields (1785-1794).
    #[test]
    fn a_reclaim_stamps_the_claim_and_the_avatar_fields() {
        let current = parcel(parcel_owner());
        let lookup = |group: Uuid| HashMap::<Uuid, u64>::new().get(&group).copied();
        let ctx = context_for(parcel_owner(), &lookup, false, false, true);

        let next = reclaim(&current, &ctx, 1_795_674_348).expect("the owner's reclaim stores");
        assert_eq!(next.owner, estate(), "the estate owner takes it");
        assert_eq!(next.claim_date, 1_795_674_348, "the claim time stamps");
        assert!(next.group.is_nil(), "the group goes");
        assert!(!next.group_owned, "and it is no longer group-owned");
        assert_eq!(next.sale_price, 0, "the sale price clears");
        assert!(next.auth_buyer.is_nil(), "the authorised buyer clears");
        assert!(next.see_avs, "SeeAVs comes back");
        assert!(next.any_av_sounds, "AnyAVSounds comes back");
        assert!(next.group_av_sounds, "GroupAVSounds comes back");
        assert_sale_bits_off(&next, "reclaim");
        assert_eq!(next.name, current.name, "the rest of the parcel stays");
    }

    /// A stranger is refused a reclaim too (1170's generic rule), and on a
    /// group-owned parcel any membership answers: the reclaim asks for no
    /// power, so `(held != 0 && powers == 0)` (539) admits a member holding
    /// anything at all.
    #[test]
    fn a_reclaim_admits_any_membership_on_a_group_parcel() {
        let current = group_parcel();
        let member = Uuid::from_u128(16);
        let stranger = Uuid::from_u128(17);

        let mut held = HashMap::new();
        held.insert(group(), 2);
        let lookup = |group: Uuid| held.get(&group).copied();
        let ctx = context_for(member, &lookup, false, false, true);
        assert!(
            reclaim(&current, &ctx, 1_795_674_348).is_some(),
            "any membership reclaims"
        );

        let empty = HashMap::<Uuid, u64>::new();
        let lookup = |group: Uuid| empty.get(&group).copied();
        let ctx = context_for(stranger, &lookup, false, false, true);
        assert!(
            reclaim(&current, &ctx, 1_795_674_348).is_none(),
            "a stranger is still refused"
        );
    }

    /// The owner's deed to the parcel's own group: the group becomes owner
    /// and group, the parcel is group-owned, the four bits come off — and the
    /// sale fields and the claim date stay, because `DeedToGroup` (772-784)
    /// writes none of them.
    #[test]
    fn a_deed_moves_the_parcel_to_its_own_group() {
        let current = parcel(parcel_owner());
        let mut held = HashMap::new();
        held.insert(group(), powers::LAND_DEED);
        let lookup = |group: Uuid| held.get(&group).copied();
        let ctx = context_for(parcel_owner(), &lookup, false, false, true);

        let next = deed(&current, &ctx, group()).expect("the owner's deed stores");
        assert_eq!(next.owner, group(), "the group owns it");
        assert_eq!(next.group, group(), "and it names its group");
        assert!(next.group_owned, "group-owned");
        assert_eq!(next.sale_price, 41, "the sale price stays");
        assert_eq!(
            next.auth_buyer,
            Uuid::from_u128(6),
            "the authorised buyer stays"
        );
        assert_eq!(next.claim_date, 1_700_000_000, "the claim date stays");
        assert_sale_bits_off(&next, "deed");
    }

    /// The group the packet names must be the parcel's own and nonzero
    /// (1894-1895), and the check runs before the gate: an administrator
    /// deeding to another group, or to the zero group, is refused like
    /// anyone.
    #[test]
    fn a_deed_refuses_a_wrong_or_zero_group() {
        let current = parcel(parcel_owner());
        let empty = HashMap::<Uuid, u64>::new();
        let lookup = |group: Uuid| empty.get(&group).copied();
        let ctx = context_for(Uuid::from_u128(18), &lookup, true, false, true);

        let other = Uuid::from_u128(19);
        assert!(
            deed(&current, &ctx, other).is_none(),
            "another group is refused, administrator included"
        );
        assert!(
            deed(&current, &ctx, Uuid::nil()).is_none(),
            "the zero group is refused"
        );
    }

    /// Only the owner can deed (1184-1185): a group member holding `LandDeed`
    /// who is not the owner is refused, an estate manager is refused, and the
    /// owner without the power — or without a membership row, or without a
    /// presence (1187-1189) — is refused. An administrator deeds anyone's
    /// grouped parcel (1181-1182).
    #[test]
    fn a_deed_is_the_owner_s_alone_unless_an_administrator() {
        let current = parcel(parcel_owner());
        let mut held = HashMap::new();
        held.insert(group(), powers::LAND_DEED);
        let lookup = |group: Uuid| held.get(&group).copied();

        let member = Uuid::from_u128(20);
        let ctx = context_for(member, &lookup, false, false, true);
        assert!(
            deed(&current, &ctx, group()).is_none(),
            "a member is not the owner"
        );

        let manager = Uuid::from_u128(21);
        let ctx = context_for(manager, &lookup, false, true, true);
        assert!(
            deed(&current, &ctx, group()).is_none(),
            "a manager is not the owner"
        );

        let owner = parcel_owner();
        let absent = context_for(owner, &lookup, false, false, false);
        assert!(
            deed(&current, &absent, group()).is_none(),
            "no presence, no deed"
        );

        let mut lesser = HashMap::new();
        lesser.insert(group(), 2);
        let lookup = |group: Uuid| lesser.get(&group).copied();
        let ctx = context_for(owner, &lookup, false, false, true);
        assert!(
            deed(&current, &ctx, group()).is_none(),
            "no LandDeed power, no deed"
        );

        let empty = HashMap::<Uuid, u64>::new();
        let lookup = |group: Uuid| empty.get(&group).copied();
        let ctx = context_for(owner, &lookup, false, false, true);
        assert!(
            deed(&current, &ctx, group()).is_none(),
            "no membership row, no deed"
        );

        let mut held = HashMap::new();
        held.insert(group(), powers::LAND_DEED);
        let lookup = |group: Uuid| held.get(&group).copied();
        let ctx = context_for(owner, &lookup, false, false, true);
        assert!(
            deed(&current, &ctx, group()).is_some(),
            "the owner with the power deeds"
        );

        let admin = Uuid::from_u128(22);
        let ctx = context_for(admin, &lookup, true, false, true);
        assert!(
            deed(&current, &ctx, group()).is_some(),
            "an administrator deeds"
        );
    }

    /// A parcel with no group never deeds (1178-1181): the packet's group can
    /// neither be zero and equal it nor be nonzero and equal it, so every
    /// deed of an ungrouped parcel is the pin's silent return. The gate's own
    /// ungrouped rule sits behind that group check, so no packet reaches it —
    /// the direct reads below pin it, for the owner holding the power and for
    /// the administrator, the rule preceding both (1180-1183).
    #[test]
    fn an_ungrouped_parcel_never_deeds() {
        let mut current = parcel(parcel_owner());
        current.group = Uuid::nil();
        let admin = Uuid::from_u128(23);
        let empty = HashMap::<Uuid, u64>::new();
        let lookup = |group: Uuid| empty.get(&group).copied();
        let ctx = context_for(admin, &lookup, true, false, true);
        assert!(
            deed(&current, &ctx, group()).is_none(),
            "a group is not the parcel's"
        );
        assert!(
            deed(&current, &ctx, Uuid::nil()).is_none(),
            "the zero group is refused before the gate"
        );

        // The gate read directly: the actor is the owner and the lookup
        // answers `LandDeed` for every group, the nil one included, so the
        // ungrouped rule is the only thing refusing — and the administrator
        // read pins the rule's place before the administrator branch.
        let always = |_group: Uuid| Some(powers::LAND_DEED);
        let owner_ctx = context_for(parcel_owner(), &always, false, false, true);
        assert!(
            !can_deed(&owner_ctx, &current),
            "the gate refuses the ungrouped parcel before the owner rule"
        );
        let admin_ctx = context_for(admin, &always, true, false, true);
        assert!(
            !can_deed(&admin_ctx, &current),
            "the ungrouped rule precedes the administrator rule (1180-1183)"
        );
    }

    /// Under bypass the module answers `m_bypassPermissionsValue` (true) in
    /// all three gates before any rule (1160, 1168, 1176), and with no module
    /// registered the handler-less facade answers true in all three
    /// (974-987, 989-1001, 1003-1015): a stranger's abandon, reclaim and deed
    /// all store.
    #[test]
    fn bypass_and_no_module_admit_anyone() {
        let current = parcel(parcel_owner());
        let stranger = Uuid::from_u128(24);
        let empty = HashMap::<Uuid, u64>::new();
        let lookup = |group: Uuid| empty.get(&group).copied();

        for mode in [PermissionMode::Bypass, PermissionMode::NoModule] {
            let mut ctx = context_for(stranger, &lookup, false, false, true);
            ctx.permissions = mode;
            assert!(
                abandon(&current, &ctx).is_some(),
                "{mode:?}: a stranger abandons"
            );
            let mut ctx = context_for(stranger, &lookup, false, false, false);
            ctx.permissions = mode;
            assert!(
                reclaim(&current, &ctx, 1_795_674_348).is_some(),
                "{mode:?}: a stranger reclaims"
            );
            let mut ctx = context_for(stranger, &lookup, false, false, false);
            ctx.permissions = mode;
            assert!(
                deed(&current, &ctx, group()).is_some(),
                "{mode:?}: a stranger deeds"
            );
        }
    }

    // The fixture-driven run. `fixtures/parcel-ownership/observations.json`
    // records what the pinned handlers stored, stamped and answered for each
    // input (`cargo xtask parcel-ownership generate` at the row's pin). This
    // suite reads the stored parcel, the claim and the gate answers; the
    // audience records the file carries — each case's walk, with the
    // sequences and overlay chunks the pin's send path delivered — are
    // replayed by the frame test `every_recorded_audience_walk_matches_the_pin`,
    // which shares the parsing and the derivation below with it.

    use serde::Deserialize;
    use std::path::Path;

    /// `fixtures/parcel-ownership/observations.json`, relative to this crate.
    fn fixture_path() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/parcel-ownership/observations.json")
    }

    pub(crate) fn fixture() -> Fixture {
        let text = std::fs::read_to_string(fixture_path()).expect("the fixture reads");
        serde_json::from_str(&text).expect("the fixture parses")
    }

    #[derive(Deserialize)]
    pub(crate) struct Fixture {
        /// The sequence clock the oracle primed `m_lastSeqId` to before every
        /// case; the frame replay primes the parcel's land clock with it.
        #[serde(rename = "primedSequence")]
        pub(crate) primed_sequence: i32,
        #[serde(rename = "seededClaim")]
        pub(crate) seeded_claim: i32,
        pub(crate) users: Users,
        pub(crate) cases: Vec<Row>,
    }

    #[derive(Deserialize)]
    pub(crate) struct Users {
        #[serde(rename = "estateOwner")]
        pub(crate) estate_owner: String,
        pub(crate) manager: String,
        #[serde(rename = "parcelOwner")]
        pub(crate) parcel_owner: String,
        pub(crate) stranger: String,
        /// The fixture's three fixed audience members besides the actor: the
        /// root over the parcel, the root over no parcel and the child.
        pub(crate) witness: String,
        pub(crate) ghost: String,
        #[serde(rename = "childAgent")]
        pub(crate) child_agent: String,
        #[serde(rename = "parcelGroup")]
        pub(crate) parcel_group: String,
        #[serde(rename = "otherGroup")]
        pub(crate) other_group: String,
    }

    #[derive(Deserialize)]
    pub(crate) struct Row {
        pub(crate) input: Input,
        pub(crate) observed: Observed,
    }

    /// The case fields this suite reads. The stored parcel's own fields reach
    /// the run through `observed.before`, which the oracle recorded before the
    /// handler ran, so the reconstruction starts from the record; the claim
    /// date stays out of the record (the stamp is volatile) and comes from the
    /// fixture's seed instead.
    #[derive(Deserialize)]
    pub(crate) struct Input {
        pub(crate) id: String,
        pub(crate) op: String,
        pub(crate) actor: String,
        pub(crate) member: bool,
        pub(crate) powers: u64,
        #[serde(rename = "userLevel")]
        user_level: i32,
        #[serde(rename = "deedGroup")]
        pub(crate) deed_group: Option<String>,
        #[serde(rename = "actorPresence")]
        pub(crate) actor_presence: String,
        #[serde(rename = "estateManagers")]
        pub(crate) estate_managers: bool,
        #[serde(rename = "noGroupsModule")]
        pub(crate) no_groups_module: bool,
        #[serde(rename = "noPermissionsModule")]
        no_permissions_module: bool,
        settings: Option<Settings>,
    }

    /// The `[Startup]` keys `DefaultPermissionsModule.Initialise`
    /// (PermissionsModule.cs 150-172) reads, with the oracle's `Settings`
    /// record defaults.
    #[derive(Deserialize, Clone)]
    struct Settings {
        #[serde(rename = "serverside_object_permissions")]
        serverside_object_permissions: bool,
        #[serde(rename = "allow_grid_gods")]
        allow_grid_gods: bool,
        #[serde(rename = "region_owner_is_god")]
        region_owner_is_god: bool,
        #[serde(rename = "region_manager_is_god")]
        region_manager_is_god: bool,
        #[serde(rename = "force_grid_gods_only")]
        force_grid_gods_only: bool,
    }

    impl Default for Settings {
        fn default() -> Self {
            Self {
                serverside_object_permissions: true,
                allow_grid_gods: true,
                region_owner_is_god: false,
                region_manager_is_god: false,
                force_grid_gods_only: false,
            }
        }
    }

    #[derive(Deserialize)]
    pub(crate) struct Observed {
        pub(crate) id: String,
        stored: bool,
        #[serde(rename = "storedLocalId")]
        stored_local_id: i32,
        claim: Claim,
        pub(crate) before: LandRecord,
        after: Option<LandRecord>,
        pub(crate) audiences: Vec<Audience>,
    }

    /// One audience member the oracle's walk recorded (Q746): the
    /// (sequence, snap) pair of every properties element the pin's send path
    /// delivered to this client, and the overlay chunks it received. The
    /// recording's `kind` and `seated` fields ride in the pair the client
    /// heard — a root over the parcel at the primed sequence with the snap
    /// flag, every other presence at -10000 — and the `currentParcelUuid`
    /// stamp is compared against nothing: the re-stamp is the gap
    /// `docs/found/Q746.md` records, which `ParcelCrossCheck` answers with no
    /// packet.
    #[derive(Deserialize)]
    pub(crate) struct Audience {
        pub(crate) tag: String,
        #[serde(rename = "agentId")]
        pub(crate) agent_id: String,
        pub(crate) properties: Vec<RecordedProperties>,
        pub(crate) overlays: usize,
        #[serde(rename = "overlaySequences")]
        pub(crate) overlay_sequences: Vec<i32>,
    }

    /// One recorded properties element's comparable pair.
    #[derive(Deserialize)]
    pub(crate) struct RecordedProperties {
        #[serde(rename = "sequenceId")]
        pub(crate) sequence_id: i32,
        #[serde(rename = "snapSelection")]
        pub(crate) snap_selection: bool,
    }

    #[derive(Deserialize)]
    struct Claim {
        seeded: i32,
        stamped: bool,
    }

    /// One `LandData` as the oracle's `Record` wrote it, before and after.
    #[derive(Deserialize)]
    pub(crate) struct LandRecord {
        #[serde(rename = "localId")]
        pub(crate) local_id: i32,
        #[serde(rename = "globalId")]
        global_id: String,
        name: String,
        description: String,
        #[serde(rename = "ownerId")]
        owner_id: String,
        #[serde(rename = "groupId")]
        pub(crate) group_id: String,
        #[serde(rename = "isGroupOwned")]
        is_group_owned: bool,
        flags: u32,
        #[serde(rename = "salePrice")]
        sale_price: i32,
        #[serde(rename = "authBuyerId")]
        auth_buyer_id: String,
        #[serde(rename = "seeAvs")]
        see_avs: bool,
        #[serde(rename = "anyAvSounds")]
        any_av_sounds: bool,
        #[serde(rename = "groupAvSounds")]
        group_av_sounds: bool,
    }

    pub(crate) fn uuid(text: &str) -> Uuid {
        text.parse()
            .unwrap_or_else(|error| panic!("the fixture's {text} parses: {error}"))
    }

    /// The stored parcel, rebuilt from the record the oracle took before the
    /// handler ran. The fields the record does not carry take neutral values:
    /// the three handlers read and write none of them, and the comparison
    /// covers none of them. The claim date is the fixture's seed.
    pub(crate) fn parcel_from(record: &LandRecord, seeded_claim: i32) -> Parcel {
        Parcel {
            id: uuid(&record.global_id),
            local_id: record.local_id,
            owner: uuid(&record.owner_id),
            group: uuid(&record.group_id),
            group_owned: record.is_group_owned,
            name: record.name.clone(),
            description: record.description.clone(),
            area: 0,
            simwide_area: 0,
            auction: 0,
            category: 0,
            claim_date: seeded_claim,
            claim_price: 0,
            sale_price: record.sale_price,
            status: 0,
            flags: record.flags,
            landing_type: 0,
            media_auto_scale: 0,
            media_id: Uuid::nil(),
            media_url: String::new(),
            music_url: Arc::from(""),
            pass_hours: 0.0,
            pass_price: 0,
            snapshot: Uuid::nil(),
            dwell: 0.0,
            media_type: String::new(),
            media_description: String::new(),
            media_size: [0, 0],
            media_loop: false,
            obscure_media: false,
            obscure_music: false,
            see_avs: record.see_avs,
            any_av_sounds: record.any_av_sounds,
            group_av_sounds: record.group_av_sounds,
            location: [0.0; 3],
            look_at: [0.0; 3],
            aabb_min: [0.0; 3],
            aabb_max: [0.0; 3],
            auth_buyer: uuid(&record.auth_buyer_id),
            other_clean_time: 0,
            environment: None,
            environment_version: 0,
            access: Vec::new(),
            stored_bitmap: None,
        }
    }

    /// The region's answers for one case, derived the way the pin's module
    /// derives them. The frame replay reads `administrator` and `permissions`
    /// to materialize the scene's own rules; the rest feed
    /// [`ownership_context`] and the gates.
    pub(crate) struct CaseContext {
        memberships: Box<dyn Fn(Uuid) -> Option<u64>>,
        pub(crate) administrator: bool,
        estate_staff: bool,
        present: bool,
        pub(crate) permissions: PermissionMode,
    }

    pub(crate) fn context_from(
        users: &Users,
        input: &Input,
        before: &LandRecord,
        actor: Uuid,
    ) -> CaseContext {
        let member = input.member;
        let powers = input.powers;
        // The groups proxy answers a membership for the actor in the parcel's
        // own group and nothing else, and no groups module registered answers
        // no membership at all (532-533). The deed gate's client-cache reader
        // (GetGroupPowers, 8474-8482) answers the actor's powers for that
        // group and 0 otherwise; on the cases the fixture carries the two
        // readers agree, so one closure answers both.
        let held = uuid(&before.group_id);
        let no_groups_module = input.no_groups_module;
        let memberships = Box::new(move |group: Uuid| -> Option<u64> {
            (member && !no_groups_module && group == held).then_some(powers)
        });

        let settings = input.settings.clone().unwrap_or_default();
        // Initialise (PermissionsModule.cs 157-168): forced grid gods only
        // also forces grid admins on and drops the two region flags.
        let allow_grid_admins = settings.force_grid_gods_only || settings.allow_grid_gods;
        let region_owner_is_admin = !settings.force_grid_gods_only && settings.region_owner_is_god;
        let region_manager_is_admin =
            !settings.force_grid_gods_only && settings.region_manager_is_god;
        // IsEstateManagerOrOwner (EstateSettings.cs 376-379): the estate
        // owner, or a manager the case added.
        let estate_staff = actor == uuid(&users.estate_owner)
            || (input.estate_managers && actor == uuid(&users.manager));
        // IsGridAdministrator (641-660): the actor's presence carries the
        // account level, so the folded rule reads the case's user level.
        let grid_admin = allow_grid_admins && input.user_level >= 200;
        // IsAdministrator (617-631). Under bypass and with no module the mode
        // arms answer in its place (the gates never reach this field), as the
        // pin's `m_bypassPermissionsValue` (641-643) and the handler-less
        // default (911-923) do, so a stranger's folded rule stays false here
        // and the recorded admission rides the mode.
        let administrator = !input.no_permissions_module
            && !actor.is_nil()
            && ((region_owner_is_admin && actor == uuid(&users.estate_owner))
                || (region_manager_is_admin && estate_staff)
                || grid_admin);
        // The mode the region installs: no module registered answers the
        // handler-less defaults, and `serverside_object_permissions = false`
        // bypasses.
        let permissions = if input.no_permissions_module {
            PermissionMode::NoModule
        } else if settings.serverside_object_permissions {
            PermissionMode::Enforce
        } else {
            PermissionMode::Bypass
        };
        // m_scene.GetScenePresence(agent) (1187-1189): the case's actor is
        // seated unless the case acts from no presence.
        let present = input.actor_presence != "none";

        CaseContext {
            memberships,
            administrator,
            estate_staff,
            present,
            permissions,
        }
    }

    fn ownership_context<'a>(
        derived: &'a CaseContext,
        actor: Uuid,
        estate_owner: Uuid,
    ) -> OwnershipContext<'a> {
        OwnershipContext {
            agent: actor,
            memberships: derived.memberships.as_ref(),
            administrator: derived.administrator,
            permissions: derived.permissions,
            estate_staff: derived.estate_staff,
            present: derived.present,
            estate_owner,
        }
    }

    /// The deed's target group, mirroring the oracle's `DeedGroupOf`: null
    /// deeds to the parcel's own group, the literals name Zero and the other
    /// group.
    pub(crate) fn deed_group_of(users: &Users, input: &Input, before: &LandRecord) -> Uuid {
        match input.deed_group.as_deref() {
            None => uuid(&before.group_id),
            Some("zero") => Uuid::nil(),
            Some("other") => uuid(&users.other_group),
            Some(text) => uuid(text),
        }
    }

    /// The port's reclaim `now`: past the seed, so the stamp is its own value
    /// and the fixture's window flag is the only claim fact compared.
    const NOW: i32 = 1_800_000_000;

    /// Every fixture case: the port stores what the pin stored, with the same
    /// fields, and the claim answers the same way.
    #[test]
    fn every_case_matches_the_pin() {
        let fixture = fixture();
        assert!(
            fixture.cases.len() >= 37,
            "the fixture carries {} cases",
            fixture.cases.len()
        );
        for row in &fixture.cases {
            check_case(&fixture, row);
        }
    }

    /// The case's acting avatar, keyed from the fixture's user table the way
    /// the oracle keyed it: `admin` and `member` act as the stranger account,
    /// their settings and powers differing.
    pub(crate) fn actor_of(users: &Users, input: &Input) -> Uuid {
        match input.actor.as_str() {
            "owner" => uuid(&users.parcel_owner),
            "estate-owner" => uuid(&users.estate_owner),
            "manager" => uuid(&users.manager),
            "stranger" | "admin" | "member" => uuid(&users.stranger),
            "group" => uuid(&users.parcel_group),
            other => panic!("{}: unknown actor {other}", input.id),
        }
    }

    fn check_case(fixture: &Fixture, row: &Row) {
        let case = &row.input.id;
        assert_eq!(case, &row.observed.id, "the row's two halves agree");
        let users = &fixture.users;
        let actor = actor_of(users, &row.input);
        let current = parcel_from(&row.observed.before, fixture.seeded_claim);
        let derived = context_from(users, &row.input, &row.observed.before, actor);
        let ctx = ownership_context(&derived, actor, uuid(&users.estate_owner));

        let outcome = match row.input.op.as_str() {
            "abandon" => abandon(&current, &ctx),
            "reclaim" => reclaim(&current, &ctx, NOW),
            "deed" => deed(
                &current,
                &ctx,
                deed_group_of(users, &row.input, &row.observed.before),
            ),
            other => panic!("{case}: unknown op {other}"),
        };

        assert_eq!(outcome.is_some(), row.observed.stored, "{case}: stored");
        match (&row.observed.after, &outcome) {
            (Some(expected), Some(parcel)) => {
                assert_eq!(
                    parcel.local_id, row.observed.stored_local_id,
                    "{case}: stored local id"
                );
                assert_record(expected, parcel, case);
            }
            (None, None) => {
                assert_eq!(row.observed.stored_local_id, -1, "{case}: nothing stored");
            }
            (Some(_), None) => panic!("{case}: the pin stored a parcel, the port did not"),
            (None, Some(_)) => panic!("{case}: the port stored a parcel, the pin did not"),
        }

        // The claim: the fixture's window flag says whether the stored claim
        // is the pin's stamp — only a reclaim stamps it (1786) — and the
        // port's own claim is the `now` it was handed or the seed it started
        // with.
        assert_eq!(
            row.observed.claim.seeded, fixture.seeded_claim,
            "{case}: the seeded claim"
        );
        match (&outcome, row.observed.claim.stamped) {
            (Some(parcel), true) => {
                assert_eq!(row.input.op, "reclaim", "{case}: only a reclaim stamps");
                assert_eq!(parcel.claim_date, NOW, "{case}: the port's claim");
            }
            (Some(parcel), false) => {
                assert_eq!(
                    parcel.claim_date, fixture.seeded_claim,
                    "{case}: the claim stays"
                );
            }
            (None, true) => panic!("{case}: the pin stamped a claim on nothing stored"),
            (None, false) => {}
        }
    }

    /// Every field the record covers, compared against the stored parcel.
    fn assert_record(record: &LandRecord, parcel: &Parcel, case: &str) {
        assert_eq!(parcel.id, uuid(&record.global_id), "{case}: id");
        assert_eq!(parcel.local_id, record.local_id, "{case}: local id");
        assert_eq!(parcel.owner, uuid(&record.owner_id), "{case}: owner");
        assert_eq!(parcel.group, uuid(&record.group_id), "{case}: group");
        assert_eq!(
            parcel.group_owned, record.is_group_owned,
            "{case}: group owned"
        );
        assert_eq!(&parcel.name, &record.name, "{case}: name");
        assert_eq!(
            &parcel.description, &record.description,
            "{case}: description"
        );
        assert_eq!(parcel.flags, record.flags, "{case}: flags");
        assert_eq!(parcel.sale_price, record.sale_price, "{case}: sale price");
        assert_eq!(
            parcel.auth_buyer,
            uuid(&record.auth_buyer_id),
            "{case}: auth buyer"
        );
        assert_eq!(parcel.see_avs, record.see_avs, "{case}: see avatars");
        assert_eq!(
            parcel.any_av_sounds, record.any_av_sounds,
            "{case}: any av sounds"
        );
        assert_eq!(
            parcel.group_av_sounds, record.group_av_sounds,
            "{case}: group av sounds"
        );
    }
}
