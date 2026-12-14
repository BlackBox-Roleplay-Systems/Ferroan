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
//     (EventManagerOnLandBuy 1806-1820, EventManagerOnValidateLandBuy
//     1827-1864, CanResell 1870-1874, HasGroupPowers 1878-1882, and the two
//     subscriptions AddRegion makes at 171-172)
//   Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs
//     (UpdateLandSold 748-770; SellLandObjects 1872-1900 and the prim-count
//     trigger at 769 are P5.38's and Q656's, and are not ported here)
//   Source/OpenSim.Region.Framework/Scenes/EventManager.cs
//     (LandBuyArgs 1115-1146, the OnLandBuy and OnLandBuyTransfer events
//     1148-1159, TriggerLandBuy 2317-2337, TriggerValidateLandBuy
//     2339-2359)
//   Source/OpenSim.Region.Framework/Scenes/Scene.PacketHandlers.cs
//     (ProcessParcelBuy 301-313)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (HandleParcelBuyRequest 8958-8966)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The money module's two handlers, SampleMoneyModule.ValidateLandBuy and
// processLandBuy (SampleMoneyModule.cs 708-728), are P5.38's: this file
// carries the events they subscribe and the flags they write, and the
// listener list is the slot they join.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The land buy: `Scene.ProcessParcelBuy` through the two triggers into the
//! land module's two handlers (Q659, P5.10).
//!
//! The UDP `ParcelBuy` reaches this through
//! `LandManagementModule.EventManagerOnValidateLandBuy` (1827-1864), which
//! answers `landValidated` and `parcelOwnerID`, and
//! `LandManagementModule.EventManagerOnLandBuy` (1806-1820), which transfers
//! the parcel when the money module validated, the land module validated and
//! the price is covered (1808). `TriggerLandBuy` (2317-2337) runs every
//! `OnLandBuy` handler before every `OnLandBuyTransfer` handler, so a money
//! module that charges in `OnLandBuy` has set `amountDebited` by the time the
//! transfer handler reads it (1802-1804).
//!
//! The shipped money module's `ValidateLandBuy` and `processLandBuy`
//! (`SampleMoneyModule.cs` 708-728) subscribe the validate and buy events
//! with P5.38; until then [`LandBuyListener`] is the empty list production
//! keeps, and with no callback `economyValidated` and `amountDebited` stay at
//! their initial values, so nothing transfers, price 0 included. The transfer
//! handler's sends (1818-1819) and `SellLandObjects` (768) are P5.38's too,
//! so a stored parcel goes out with no packet from this row.
//!
//! The observations behind each branch are in
//! [fixtures/land-buy](../../../../fixtures/land-buy/README.md), recorded
//! by `tools/land-buy-oracle` from the pinned handlers.

use uuid::Uuid;

use super::{Parcel, edit::flags, edit::powers};

/// `EventManager.LandBuyArgs` (EventManager.cs 1115-1146).
///
/// The field initializers are the pin's: the two validators' flags start
/// false, the money module's two amounts start at zero and `parcelOwnerID`
/// starts at the nil uuid, so a buy with no callback carries all of them at
/// those values into the transfer gate (1808). The constructor at 1132-1145
/// sets the nine input fields; `ProcessParcelBuy` (Scene.PacketHandlers.cs
/// 304-306) is the only caller, and [`LandBuyArgs::default`] is its shape for
/// the five fields no input carries.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LandBuyArgs {
    /// `agentId` — the buyer. `HandleParcelBuyRequest` (LLClientView.cs
    /// 8958-8966) passes the circuit's own agent id, which after the
    /// template's `NeedValidateIDs` gate is the packet's `AgentData.AgentID`.
    pub agent_id: Uuid,
    /// `groupId` — the packet's `Data.GroupID`.
    pub group_id: Uuid,
    /// `parcelOwnerID` — the validate handler's answer (1859); nil until it
    /// admits the buy. No handler in this row reads it.
    pub parcel_owner_id: Uuid,
    /// `final` — the packet's `Data.Final`, "true if buyer is in tier". No
    /// handler in this row reads it; the field is carried as the pin builds
    /// it.
    pub final_: bool,
    /// `groupOwned` — the packet's `Data.IsGroupOwned`.
    pub group_owned: bool,
    /// `removeContribution` — the packet's `Data.RemoveContribution`. No
    /// handler in this row reads it.
    pub remove_contribution: bool,
    /// `parcelLocalID` — the packet's `Data.LocalID`.
    pub parcel_local_id: i32,
    /// `parcelArea` — the packet's `ParcelData.Area`. `UpdateLandSold`'s
    /// `area` parameter is unread there too (748-770 stores no area).
    pub parcel_area: i32,
    /// `parcelPrice` — the packet's `ParcelData.Price`.
    pub parcel_price: i32,
    /// `authenticated` — `HandleParcelBuyRequest` hardcodes false (8965).
    pub authenticated: bool,
    /// `landValidated` — the land module's validate handler's answer (1860).
    pub land_validated: bool,
    /// `economyValidated` — the money module's `ValidateLandBuy`
    /// (SampleMoneyModule.cs 708-718), which P5.38 subscribes.
    pub economy_validated: bool,
    /// `transactionID` — zero. No handler in this row sets it, and
    /// `UpdateLandSold`'s `AuctionID` parameter is commented out at its one
    /// use (LandObject.cs 755), so neither stores it.
    pub transaction_id: i32,
    /// `amountDebited` — the money module's `processLandBuy`
    /// (SampleMoneyModule.cs 720-728), which P5.38 subscribes.
    pub amount_debited: i32,
}

/// The region's answers to the validate handler's questions, folded by the
/// caller the way [`super::edit::EditContext`] folds the editor's.
pub struct BuyContext<'a> {
    /// `RegionSettings.AllowLandResell` (`CanResell` 1872).
    pub allow_land_resell: bool,
    /// `EstateSettings.IsEstateManagerOrOwner(parcelOwnerID)` (1873), folded
    /// for the parcel's owner: `CanResell` asks about the owner, not the
    /// buyer.
    pub estate_staff: bool,
    /// `Permissions.IsAdministrator(parcelOwnerID)` (1874), folded for the
    /// parcel's owner the way `CanEditParcelProperties` folds it for the
    /// editor: under bypass `IsGridAdministrator` (PermissionsModule.cs
    /// 641-643) answers the module's value for a non-nil user, after
    /// `IsAdministrator`'s own nil check (619-620); with no module registered
    /// the handler-less `Scene.Permissions.IsAdministrator` (911-923) answers
    /// true.
    pub administrator: bool,
    /// `HasGroupPowers`' membership (1878-1882):
    /// `IGroupsModule.GetMembershipData(groupId, agentId)`'s `GroupPowers`
    /// for the buyer. `None` is no membership, which is also what no groups
    /// module answers.
    pub memberships: &'a dyn Fn(Uuid) -> Option<u64>,
}

/// `LandManagementModule.CanResell` (1870-1874): whether land owned by the
/// parcel's owner may be sold here. Without the estate's "allow land resell"
/// only the estate owner, its managers and administrators sell land.
pub fn can_resell(ctx: &BuyContext<'_>) -> bool {
    ctx.allow_land_resell || ctx.estate_staff || ctx.administrator
}

/// `LandManagementModule.HasGroupPowers` (1878-1882): the buyer belongs to
/// the group with every one of the wanted powers.
fn has_group_powers(ctx: &BuyContext<'_>, group: Uuid, wanted: u64) -> bool {
    match (ctx.memberships)(group) {
        Some(held) => (held & wanted) == wanted,
        None => false,
    }
}

/// `LandManagementModule.EventManagerOnValidateLandBuy` (1827-1864).
///
/// `current` is the parcel `m_landList.TryGetValue` (1831-1836) found: the
/// caller does the lookup and calls this only for a parcel that exists,
/// because the handler's false branch returns without answering. The guard at
/// 1829 skips a buy another validator already admitted.
pub fn validate_land_buy(current: &Parcel, args: &mut LandBuyArgs, ctx: &BuyContext<'_>) {
    if args.land_validated {
        return;
    }
    // Only ForSale puts a parcel up for sale. "Sell objects with land"
    // (SellParcelObjects) says what goes with a sale, and the viewer's
    // "Cancel land sale" leaves it set: taken alone it would let anyone buy
    // the parcel, and the owner's objects on it, for nothing (1842-1845).
    let mut land_for_sale = (current.flags & flags::FOR_SALE) != 0;
    if land_for_sale && !can_resell(ctx) {
        land_for_sale = false;
    }
    // A purchase for a group needs the buyer's "Deed land and buy land for
    // group" ability in that group (1850-1852).
    if args.group_owned
        && (args.group_id.is_nil() || !has_group_powers(ctx, args.group_id, powers::LAND_DEED))
    {
        land_for_sale = false;
    }
    if (current.auth_buyer.is_nil() || current.auth_buyer == args.agent_id)
        && args.parcel_price >= current.sale_price
        && land_for_sale
    {
        args.parcel_owner_id = current.owner;
        args.land_validated = true;
    }
}

/// The gate at `EventManagerOnLandBuy`'s first line (1808): the economy has
/// been validated, the land has been validated, and the money module reports
/// the price as paid — `amountDebited` covering the price when the price is
/// above zero.
pub fn transfer_admitted(args: &LandBuyArgs) -> bool {
    args.economy_validated
        && args.land_validated
        && (args.parcel_price <= 0 || args.amount_debited >= args.parcel_price)
}

/// `LandObject.UpdateLandSold`'s data change (748-770): the copy, the new
/// owner and group, the claim fields, and the four sale and directory bits
/// cleared. `now` is `Util.UnixTimeSinceEpoch()` (757) for the claim date.
///
/// The pin's `SellLandObjects` (768, the body at 1872-1900) and the
/// prim-count trigger (769) are not here: the object move is P5.38's, and no
/// prim-count module is registered yet (Q656). The `AuctionID` parameter's
/// one write is commented out (755) and the `area` parameter is unread, so
/// neither stores, and `previousOwner` (766) exists only for the object move.
pub fn land_sold(current: &Parcel, args: &LandBuyArgs, now: i32) -> Parcel {
    let mut next = current.clone();
    // Land bought for a group belongs to the group, as land deeded to it
    // does (751, DeedToGroup 773-776).
    next.owner = if args.group_owned {
        args.group_id
    } else {
        args.agent_id
    };
    next.group = args.group_id;
    next.group_owned = args.group_owned;
    next.claim_date = now;
    next.claim_price = args.parcel_price;
    next.sale_price = 0;
    next.auth_buyer = Uuid::nil();
    next.flags &= !(flags::FOR_SALE
        | flags::FOR_SALE_OBJECTS
        | flags::SELL_PARCEL_OBJECTS
        | flags::SHOW_DIRECTORY);
    next
}

/// One `OnLandBuy` handler. The shipped money module's `processLandBuy`
/// (SampleMoneyModule.cs 720-728) joins this list with P5.38, and the tests
/// stand in for it; a handler only writes the args' flags.
pub type LandBuyListener = Box<dyn Fn(&mut LandBuyArgs) + Send>;

/// What one buy recorded: the args after each phase and what the transfer
/// handler stored.
#[derive(Debug, PartialEq)]
pub struct BuyOutcome {
    /// The args after `TriggerValidateLandBuy` (EventManager.cs 2339-2359)
    /// ran every `OnValidateLandBuy` handler.
    pub after_validate: LandBuyArgs,
    /// The args after `TriggerLandBuy`'s `OnLandBuy` handlers ran
    /// (2317-2337).
    pub after_buy: LandBuyArgs,
    /// The args after `TriggerLandBuy`'s `OnLandBuyTransfer` handlers ran.
    /// The transfer handler writes no flag, so these are the args the gate
    /// saw.
    pub after_transfer: LandBuyArgs,
    /// Whether the transfer gate (1808) admitted the buy.
    pub admitted: bool,
    /// The parcel `UpdateLandObject` (LandManagementModule.cs 252-275)
    /// received from `UpdateLandSold` (765) when the gate admitted and the
    /// handler's own lookup (1810-1815) found the parcel.
    pub stored: Option<Parcel>,
}

/// `Scene.ProcessParcelBuy` (Scene.PacketHandlers.cs 301-313): build nothing
/// — the args arrive as the packet handler made them — then validate, then
/// buy, then transfer, in the pin's order.
///
/// `find` answers `m_landList.TryGetValue` (1831-1836, 1810-1815); the
/// handler's false branch returns without answering, so each phase looks the
/// parcel up again. `listeners` is the `OnLandBuy` delegate list
/// (EventManager.cs 1152), empty until P5.38 subscribes the money module.
/// `now` is the frame's `Util.UnixTimeSinceEpoch` (rez::unix_seconds) for
/// `UpdateLandSold`'s claim date.
///
/// The pin's per-handler try/catch (2325-2334) has no Rust counterpart: a
/// handler here is a total function, so there is no exception to isolate.
pub fn process_parcel_buy(
    find: &dyn Fn(i32) -> Option<Parcel>,
    args: LandBuyArgs,
    ctx: &BuyContext<'_>,
    listeners: &[LandBuyListener],
    now: i32,
) -> BuyOutcome {
    let mut args = args;
    // TriggerValidateLandBuy (2339-2359): the land module's validator, the
    // only OnValidateLandBuy handler until P5.38 adds the money module's
    // ValidateLandBuy (SampleMoneyModule.cs 708-718) to the same event.
    if let Some(current) = find(args.parcel_local_id) {
        validate_land_buy(&current, &mut args, ctx);
    }
    let after_validate = args.clone();
    // TriggerLandBuy (2317-2337): every OnLandBuy handler first, so a money
    // module that charges there has recorded the payment before the transfer
    // handler runs (LandManagementModule.cs 1802-1804).
    for listener in listeners {
        listener(&mut args);
    }
    let after_buy = args.clone();
    // Then every OnLandBuyTransfer handler: the land module's
    // EventManagerOnLandBuy (1806-1820), whose gate is 1808 and whose
    // transfer is UpdateLandSold (748-770). Its two sends (1818-1819) are
    // P5.38's.
    let admitted = transfer_admitted(&args);
    let stored = if admitted {
        find(args.parcel_local_id).map(|current| land_sold(&current, &args, now))
    } else {
        None
    };
    BuyOutcome {
        after_validate,
        after_buy,
        after_transfer: args,
        admitted,
        stored,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parcels::test_parcel_cover;

    fn buyer() -> Uuid {
        Uuid::from_u128(0xb1)
    }

    fn owner() -> Uuid {
        Uuid::from_u128(0xa1)
    }

    fn group() -> Uuid {
        Uuid::from_u128(0xf1)
    }

    /// The single parcel `test_parcel_cover` builds, with `flags` as its
    /// stored flags and a 500 sale price unless the test says otherwise.
    fn parcel_with(flags: u32) -> Parcel {
        let mut parcel = test_parcel_cover(owner(), flags).by_local_id(1).cloned().unwrap();
        parcel.sale_price = 500;
        parcel
    }

    fn parcel_for_sale() -> Parcel {
        parcel_with(flags::FOR_SALE)
    }

    /// The memberships answer: only the given group, with the given powers.
    fn memberships_for(member_of: Option<(Uuid, u64)>) -> impl Fn(Uuid) -> Option<u64> {
        move |group| {
            member_of
                .as_ref()
                .filter(|(held, _)| *held == group)
                .map(|(_, powers)| *powers)
        }
    }

    fn context<'a>(
        allow_land_resell: bool,
        estate_staff: bool,
        administrator: bool,
        memberships: &'a (dyn Fn(Uuid) -> Option<u64> + 'a),
    ) -> BuyContext<'a> {
        BuyContext {
            allow_land_resell,
            estate_staff,
            administrator,
            memberships,
        }
    }

    /// The default answers: resale allowed, the owner neither estate staff
    /// nor administrator, no memberships.
    fn open_context<'a>(memberships: &'a (dyn Fn(Uuid) -> Option<u64> + 'a)) -> BuyContext<'a> {
        context(true, false, false, memberships)
    }

    fn args_for(price: i32) -> LandBuyArgs {
        LandBuyArgs {
            agent_id: buyer(),
            parcel_local_id: 1,
            parcel_price: price,
            ..Default::default()
        }
    }

    /// 1854-1861: the admitted buy sets both answers.
    #[test]
    fn the_admitted_buy_sets_land_validated_and_the_owner() {
        let parcel = parcel_for_sale();
        let memberships = memberships_for(None);
        let ctx = open_context(&memberships);
        let mut args = args_for(500);
        validate_land_buy(&parcel, &mut args, &ctx);
        assert!(args.land_validated, "the price covers and the parcel is up");
        assert_eq!(args.parcel_owner_id, owner());
    }

    /// 1842-1845: SellParcelObjects alone is not a sale.
    #[test]
    fn sell_parcel_objects_alone_does_not_validate() {
        let mut parcel = parcel_with(flags::SELL_PARCEL_OBJECTS);
        parcel.sale_price = 0;
        let memberships = memberships_for(None);
        let ctx = open_context(&memberships);
        let mut args = args_for(0);
        validate_land_buy(&parcel, &mut args, &ctx);
        assert!(
            !args.land_validated,
            "the objects bit is not the ForSale bit"
        );
        assert_eq!(args.parcel_owner_id, Uuid::nil());
    }

    /// 1854: the price must cover the sale price; one less refuses.
    #[test]
    fn a_short_price_does_not_validate() {
        let parcel = parcel_for_sale();
        let memberships = memberships_for(None);
        let ctx = open_context(&memberships);
        let mut args = args_for(499);
        validate_land_buy(&parcel, &mut args, &ctx);
        assert!(!args.land_validated);
        assert_eq!(args.parcel_owner_id, Uuid::nil(), "no answer is stored");
    }

    /// 1854: an authorised buyer other than the requester refuses, and the
    /// authorised one is admitted.
    #[test]
    fn a_wrong_authorised_buyer_does_not_validate() {
        let mut parcel = parcel_for_sale();
        parcel.auth_buyer = Uuid::from_u128(0xb2);
        let memberships = memberships_for(None);
        let ctx = open_context(&memberships);
        let mut args = args_for(500);
        validate_land_buy(&parcel, &mut args, &ctx);
        assert!(
            !args.land_validated,
            "the packet's buyer is not the authorised one"
        );

        args.agent_id = parcel.auth_buyer;
        validate_land_buy(&parcel, &mut args, &ctx);
        assert!(args.land_validated, "the authorised buyer is admitted");
    }

    /// 1847-1848 with 1870-1874: resale blocked refuses, and each of the
    /// three answers unblocks it. The questions ask about the parcel's
    /// owner, which the caller folds.
    #[test]
    fn resale_blocked_by_the_owner_answers() {
        let parcel = parcel_for_sale();
        let memberships = memberships_for(None);

        let blocked = context(false, false, false, &memberships);
        let mut args = args_for(500);
        validate_land_buy(&parcel, &mut args, &blocked);
        assert!(!args.land_validated, "the owner is nobody here");

        for ctx in [
            context(false, true, false, &memberships),
            context(false, false, true, &memberships),
            context(true, false, false, &memberships),
        ] {
            let mut args = args_for(500);
            validate_land_buy(&parcel, &mut args, &ctx);
            assert!(args.land_validated, "one of the three answers admits");
        }
    }

    /// 1850-1852: a group buy needs the LandDeed power in that group, and a
    /// zero group id refuses whatever the powers say.
    #[test]
    fn the_group_buy_needs_the_deed_power() {
        let parcel = parcel_for_sale();
        let group_args = || {
            let mut args = args_for(500);
            args.group_owned = true;
            args.group_id = group();
            args
        };

        let none = memberships_for(None);
        let mut args = group_args();
        validate_land_buy(&parcel, &mut args, &open_context(&none));
        assert!(!args.land_validated, "no membership is no powers");

        let zero = memberships_for(Some((group(), 0)));
        let mut args = group_args();
        validate_land_buy(&parcel, &mut args, &open_context(&zero));
        assert!(!args.land_validated, "a member without the power");

        let held = memberships_for(Some((group(), powers::LAND_DEED)));
        let mut args = group_args();
        validate_land_buy(&parcel, &mut args, &open_context(&held));
        assert!(args.land_validated, "the member with the power");

        // A partial power still admits: 1881 asks that every wanted bit is
        // held, and LandDeed plus another bit holds it.
        let extra = memberships_for(Some((group(), powers::LAND_DEED | 1)));
        let mut args = group_args();
        validate_land_buy(&parcel, &mut args, &open_context(&extra));
        assert!(args.land_validated);

        // The power held in another group does not carry (1880 asks the
        // membership of the group being bought for).
        let other = memberships_for(Some((Uuid::from_u128(0xf2), powers::LAND_DEED)));
        let mut args = group_args();
        validate_land_buy(&parcel, &mut args, &open_context(&other));
        assert!(!args.land_validated, "the other group's power is not this one");

        // A zero group id refuses even a held power (1851).
        let mut args = args_for(500);
        args.group_owned = true;
        args.group_id = Uuid::nil();
        validate_land_buy(&parcel, &mut args, &open_context(&held));
        assert!(!args.land_validated, "the zero group is not a group");
    }

    /// 1829: a buy another validator already admitted is not re-validated.
    /// The inputs would admit, so a port that dropped the guard overwrites
    /// the earlier answer with the parcel's own owner.
    #[test]
    fn the_guard_skips_an_admitted_buy() {
        let parcel = parcel_for_sale();
        let memberships = memberships_for(None);
        let ctx = open_context(&memberships);
        let mut args = args_for(500);
        args.land_validated = true;
        args.parcel_owner_id = Uuid::from_u128(0xb2);
        validate_land_buy(&parcel, &mut args, &ctx);
        assert!(args.land_validated);
        assert_eq!(
            args.parcel_owner_id,
            Uuid::from_u128(0xb2),
            "the earlier answer stands, not the parcel's owner"
        );
    }

    /// 1808: the gate's three terms and the price boundary.
    #[test]
    fn the_gate_reads_the_three_flags() {
        let base = |economy: bool, land: bool, price: i32, debited: i32| LandBuyArgs {
            economy_validated: economy,
            land_validated: land,
            parcel_price: price,
            amount_debited: debited,
            ..Default::default()
        };
        assert!(!transfer_admitted(&base(false, true, 0, 0)), "no economy");
        assert!(!transfer_admitted(&base(true, false, 0, 0)), "no land");
        assert!(transfer_admitted(&base(true, true, 0, 0)), "price 0 needs no debit");
        assert!(
            transfer_admitted(&base(true, true, -5, 0)),
            "a negative price passes"
        );
        assert!(transfer_admitted(&base(true, true, 500, 500)), "covered exactly");
        assert!(!transfer_admitted(&base(true, true, 500, 499)), "one short");
    }

    /// 748-770: the stored copy carries the new owner and group, the claim
    /// fields and the four cleared bits, and nothing else moves.
    #[test]
    fn the_sold_copy_is_the_pins() {
        let mut current = parcel_for_sale();
        current.group = group();
        current.flags |= flags::FOR_SALE_OBJECTS | flags::SHOW_DIRECTORY | flags::ALLOW_FLY;
        current.claim_price = 1;
        current.claim_date = 7;
        let mut args = args_for(500);
        args.group_owned = true;
        args.group_id = group();
        let sold = land_sold(&current, &args, 42);
        assert_eq!(sold.owner, group(), "a group buy belongs to the group");
        assert_eq!(sold.group, group());
        assert!(sold.group_owned);
        assert_eq!(sold.claim_date, 42);
        assert_eq!(sold.claim_price, 500);
        assert_eq!(sold.sale_price, 0);
        assert_eq!(sold.auth_buyer, Uuid::nil());
        assert_eq!(
            sold.flags,
            flags::ALLOW_FLY,
            "the four bits clear, the rest stay"
        );
        assert_eq!(sold.id, current.id, "the global id stays");
        assert_eq!(sold.local_id, current.local_id);
        assert_eq!(sold.area, current.area, "the area is unread at 748-770");
        assert_eq!(sold.auction, current.auction, "the auction id is commented out");

        // A personal buy takes the buyer, keeps the packet's group field and
        // leaves the parcel personal.
        let mut args = args_for(500);
        args.group_id = group();
        let sold = land_sold(&current, &args, 42);
        assert_eq!(sold.owner, buyer());
        assert_eq!(sold.group, group(), "GroupID stores the packet's field as-is");
        assert!(!sold.group_owned);
    }

    /// 301-313 through 2317-2337: the phases run in the pin's order, the
    /// listener's money is in place before the transfer handler reads it, and
    /// with no listener nothing transfers even at price 0.
    #[test]
    fn the_pipeline_runs_the_phases_in_the_pins_order() {
        // No listener: the flags keep their initial values and the gate
        // refuses, price 0 included (the row's "with no callback").
        let mut free = parcel_with(flags::FOR_SALE);
        free.sale_price = 0;
        let find = |local_id: i32| (local_id == 1).then(|| free.clone());
        let memberships = memberships_for(None);
        let ctx = open_context(&memberships);
        let outcome = process_parcel_buy(&find, args_for(0), &ctx, &[], 42);
        assert!(
            outcome.after_validate.land_validated,
            "the land half answers"
        );
        assert!(!outcome.admitted, "no money callback, no transfer");
        assert!(outcome.stored.is_none());
        assert_eq!(outcome.after_transfer.amount_debited, 0);

        // A listener that charges stands in for processLandBuy: the money is
        // in the args before the transfer handler's gate reads them, so the
        // priced buy transfers.
        let sold = parcel_for_sale();
        let find = |local_id: i32| (local_id == 1).then(|| sold.clone());
        let listeners: Vec<LandBuyListener> = vec![Box::new(|args: &mut LandBuyArgs| {
            args.economy_validated = true;
            args.amount_debited = args.parcel_price;
        })];
        let outcome = process_parcel_buy(&find, args_for(500), &ctx, &listeners, 42);
        assert!(outcome.admitted);
        let stored = outcome.stored.expect("the transfer stores");
        assert_eq!(stored.owner, buyer());
        assert_eq!(stored.claim_price, 500);
        assert_eq!(stored.claim_date, 42);

        // The listener runs after the validate phase and before the transfer:
        // an ordering that ran the transfer first would see no debit and
        // store nothing here. A listener that validates without charging
        // leaves the priced buy untransferred.
        let priced = parcel_for_sale();
        let find = |local_id: i32| (local_id == 1).then(|| priced.clone());
        let listeners: Vec<LandBuyListener> =
            vec![Box::new(|args: &mut LandBuyArgs| args.economy_validated = true)];
        let outcome = process_parcel_buy(&find, args_for(500), &ctx, &listeners, 42);
        assert!(!outcome.admitted, "validated but not paid");
        assert!(outcome.stored.is_none());
    }

    /// 1831-1836 and 1810-1815: a missing parcel answers nothing in either
    /// phase, and the listener still runs.
    #[test]
    fn a_missing_parcel_answers_nothing() {
        let memberships = memberships_for(None);
        let ctx = open_context(&memberships);
        let find = |_local_id: i32| None::<Parcel>;
        let listeners: Vec<LandBuyListener> = vec![Box::new(|args: &mut LandBuyArgs| {
            args.economy_validated = true;
            args.amount_debited = args.parcel_price;
        })];
        let outcome = process_parcel_buy(&find, args_for(0), &ctx, &listeners, 42);
        assert!(!outcome.after_validate.land_validated);
        assert!(outcome.after_buy.economy_validated, "the money phase runs");
        assert!(
            !outcome.admitted,
            "the money alone does not admit: landValidated stayed false"
        );
        assert!(outcome.stored.is_none(), "the lookup finds nothing");
    }
}
