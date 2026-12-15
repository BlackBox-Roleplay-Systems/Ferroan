// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Land-buy oracle for Q659 (P5.10): the callback flags and the stored parcel
// the pinned land buy produces.
//
// Drives the real path: `Scene.ProcessParcelBuy` (Scene.PacketHandlers.cs
// 301-313) through the real `EventManager` triggers into the real
// `LandManagementModule.EventManagerOnValidateLandBuy` (1827-1864) and
// `EventManagerOnLandBuy` (1806-1820), over the real `LandObject.UpdateLandSold`
// (748-770) and the module's own `UpdateLandObject` (252-275), with the real
// `DefaultPermissionsModule` and — where the case subscribes it — the real
// `SampleMoneyModule.ValidateLandBuy`/`processLandBuy` (708-728), subscribed
// the way the module's `AddRegion` (168-169) subscribes them: delegates over
// the two private methods, because `AddRegion`'s HTTP registration needs a
// `MainServer` this process does not have. A recorder subscribed last in each
// phase snapshots the `LandBuyArgs` after every handler of that phase ran, so
// the fixture is the recorded callback the row closes on: the flags after the
// validate phase, after the buy phase and after the transfer phase, whether
// the transfer stored, and the full `LandData` before and after.
//
// The money cases come in three shapes: the shipped module subscribed (the
// stock region's), no handler at all (the state this row's production code is
// in until P5.38 subscribes the module — the row's "with no callback the
// flags stay false and nothing transfers, including price 0"), and a stand-in
// that supplies the gate's inputs directly, for the `amountDebited` short of
// the price shape the shipped module cannot produce (it always debits the
// full price). The stand-in only supplies inputs; every decision recorded is
// the pin's own code.
//
// It writes fixtures/land-buy/. Ordinary `cargo xtask check` does not run it.
// See README.md.

using System.Reflection;
using System.Text.Json;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.CoreModules.World.Permissions;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Region.OptionalModules.World.MoneyModule;
using OpenSim.Services.Interfaces;
using RegionInfo = OpenSim.Framework.RegionInfo;

namespace Ferroan.LandBuyOracle;

/// <summary>
/// Observations of the land buy at Pin10 7dbaf74dd6: the two
/// <c>LandManagementModule</c> handlers the UDP <c>ParcelBuy</c> reaches
/// through <c>Scene.ProcessParcelBuy</c>, the money module's two handlers
/// that feed the transfer gate, and the <c>LandData</c>
/// <c>UpdateLandSold</c> stores when the gate admits.
/// </summary>
/// <remarks>
/// The scene is a real <c>Scene</c> over a real <c>RegionInfo</c>, the land
/// channel is the real <c>LandManagementModule</c> wired the way
/// <c>ServicesConnectorModule</c> wires it (<c>Initialise</c>,
/// <c>AddRegion</c>, <c>RegionLoaded</c>), the parcel is a real
/// <c>LandObject</c> added through the module's own <c>AddLandObject</c>, and
/// the permission decision is the real <c>DefaultPermissionsModule</c>. The
/// region holds no clients and no presences, so the transfer handler's two
/// sends (1818-1819, P5.38's) and <c>SellLandObjects</c>' presence lookups
/// have nothing to walk; the recording carries the flags and the stored data,
/// which is what this row owns. Nothing here reimplements a decision.
/// </remarks>
static class Program
{
    static UUID Id(string tail) => new("00000000-0000-4000-8000-" + tail.PadLeft(12, '0'));

    static readonly UUID Scope = Id("5c0be");
    static readonly UUID EstateOwner = Id("e1");
    static readonly UUID Manager = Id("e2");
    static readonly UUID ParcelOwner = Id("a1");
    /// <summary>The buyer in every case: the handler asks about the parcel's
    /// owner, never the buyer's rank.</summary>
    static readonly UUID Buyer = Id("b1");
    /// <summary>A second id: the authorised buyer in its case, and the
    /// grid-god owner in the admin-resale case.</summary>
    static readonly UUID Other = Id("b2");
    static readonly UUID ParcelGroup = Id("f1");
    static readonly UUID OtherGroup = Id("f2");

    const int RegionSize = 256;

    /// <summary><c>LandData</c>'s own default flags (LandData.cs 60-64), the
    /// seven bits the god mark writes. Every case sets them, so a recorded
    /// refusal shows the sale bits absent and a recorded transfer shows the
    /// four cleared bits leaving these seven.</summary>
    const uint BaseFlags = 0x2800_204b;

    /// <summary>Every bit <c>UpdateLandSold</c> clears (LandObject.cs 761),
    /// read off the package the pin binds and recorded once below.</summary>
    const uint SaleAndDirectory = (uint)(ParcelFlags.ForSale | ParcelFlags.ForSaleObjects
        | ParcelFlags.SellParcelObjects | ParcelFlags.ShowDirectory);

    /// <summary>The `[Startup]` keys <c>DefaultPermissionsModule.Initialise</c>
    /// reads.</summary>
    record Settings(
        string permissionmodules = "DefaultPermissionsModule",
        bool serverside_object_permissions = true,
        bool allow_grid_gods = true,
        bool region_owner_is_god = false,
        bool region_manager_is_god = false,
        bool force_grid_gods_only = false,
        bool automatic_gods = false,
        bool implicit_gods = false)
    {
        public IConfigSource Config()
        {
            var config = new IniConfigSource();
            var startup = config.AddConfig("Startup");
            foreach (var setting in JsonSerializer.SerializeToElement(this).EnumerateObject())
                startup.Set(setting.Name, setting.Value.ToString());
            return config;
        }
    }

    /// <summary>The money module's two handlers' outputs for the gate shapes
    /// the shipped module cannot produce: the validate phase's answer and the
    /// buy phase's debit. The stand-in mirrors the module's split
    /// (708-728): <c>economyValidated</c> in the validate phase, and
    /// <c>amountDebited</c> in the buy phase only when validated.</summary>
    record MoneyStandIn(bool EconomyValidated, int AmountDebited);

    /// <summary>One observation input.</summary>
    record Case(
        string Id,
        // The parcel before the buy. OwnerId null is the parcel owner; the
        // buyer is always the stranger.
        string OwnerId = null,
        string GroupId = null,
        bool GroupOwned = false,
        uint? Flags = null,
        int StartSalePrice = 0,
        string StartAuthBuyer = null,
        // The owner's account level, which `IsGridAdministrator` (641-660)
        // reads from the account service for the admin-resale case.
        int OwnerUserLevel = 0,
        // The packet's blocks (HandleParcelBuyRequest 8958-8966 reads these;
        // `authenticated` is the handler's hardcoded false).
        string BuyGroupId = null,
        bool Final = false,
        bool BuyGroupOwned = false,
        bool RemoveContribution = false,
        // Buys local id 99, which the region does not hold.
        bool UnknownParcel = false,
        int Area = 768,
        int Price = 0,
        // The region and the estate.
        bool AllowLandResell = true,
        bool EstateManagers = false,
        // The groups module's answer for the group being bought for.
        bool Member = false,
        ulong Powers = 0,
        // The money module: subscribe the shipped handlers, or a stand-in
        // for the gate shapes the shipped module cannot produce. With both
        // off the region holds no money handler at all — the state this
        // row's production code is in until P5.38.
        bool MoneyModule = true,
        bool SellEnabled = true,
        MoneyStandIn Money = null,
        // A stand-in validator subscribed before the land module's, marking
        // the buy validated (1829's guard).
        bool PreValidated = false,
        bool NoPermissionsModule = false,
        Settings Settings = null);

    static readonly Case[] Cases =
    [
        // The admitted buy: ForSale, the price covers, no authorised buyer,
        // the shipped module validated and charged. The packet carries the
        // passthrough fields at non-default values so the recording shows
        // them carried (no handler in this row reads them).
        new("buy-admitted", Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            StartSalePrice: 500, Price: 500, Final: true, RemoveContribution: true),
        // An offered price above the sale price buys at the offered price:
        // the claim stores what the packet carried (759).
        new("buy-price-above-sale", Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            StartSalePrice: 500, Price: 700),
        // 1854: the price must cover the sale price. The money module still
        // validates and debits — its handlers run whatever the land half
        // answered — and the transfer gate refuses on landValidated.
        new("buy-price-short", Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            StartSalePrice: 500, Price: 499),
        // The signed comparison at 1854: a negative offered price against a
        // zero sale price is short, and the gate's `<= 0` term would have
        // passed it had the land half admitted.
        new("buy-negative-price", Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            Price: -5),
        // 1842-1845: "Sell objects with land" alone is not a sale. The
        // viewer's cancel leaves the bit set, and the money half still
        // charges; nothing transfers.
        new("buy-not-for-sale-objects-bit-only",
            Flags: BaseFlags | (uint)ParcelFlags.SellParcelObjects,
            StartSalePrice: 500, Price: 500),
        // The family's other object bit on its own: `ForSaleObjects` (128),
        // the bit `llSetParcelForSale`'s PARCEL_SALE_OBJECTS option sets
        // beside `ForSale` (LSLSystemAPI.cs 10502) and the transfer mask
        // clears (LandObject.cs 760). The validate term reads `ForSale`
        // alone (1845), so this refuses too — the validate-side decoy
        // beside `buy-clears-all-four-bits`'s transfer-side mask: a port
        // that widens the term to the family fails the replay here. The
        // money half still charges; nothing transfers.
        new("buy-not-for-sale-for-sale-objects-bit-only",
            Flags: BaseFlags | (uint)ParcelFlags.ForSaleObjects,
            StartSalePrice: 500, Price: 500),
        // The same refusal with no sale bit at all.
        new("buy-not-for-sale-plain", Flags: BaseFlags, StartSalePrice: 500, Price: 500),
        // 1854: an authorised buyer other than the requester refuses.
        new("buy-wrong-authorised-buyer", Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            StartSalePrice: 500, StartAuthBuyer: Other.ToString(), Price: 500),
        // The authorised buyer is admitted.
        new("buy-right-authorised-buyer", Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            StartSalePrice: 500, StartAuthBuyer: Buyer.ToString(), Price: 500),
        // 1847-1848 with 1870-1874: resale blocked — the estate flag off and
        // the parcel's owner neither estate staff nor administrator.
        new("buy-resale-blocked", Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            StartSalePrice: 500, Price: 500, AllowLandResell: false),
        // CanResell's estate term asks about the parcel's owner: the estate
        // owner sells with the flag off.
        new("buy-resale-estate-owner", OwnerId: EstateOwner.ToString(),
            Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            StartSalePrice: 500, Price: 500, AllowLandResell: false),
        // A listed manager selling with the flag off.
        new("buy-resale-manager", OwnerId: Manager.ToString(),
            Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            StartSalePrice: 500, Price: 500, AllowLandResell: false,
            EstateManagers: true),
        // IsAdministrator's grid term on the owner: the account service
        // answers the owner a level of 200 (641-660).
        new("buy-resale-admin-owner", OwnerId: Other.ToString(), OwnerUserLevel: 200,
            Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            StartSalePrice: 500, Price: 500, AllowLandResell: false),
        // Under bypass `IsGridAdministrator` (641-643) answers the module's
        // bypass value for a non-nil user, so the owner is an administrator
        // and CanResell passes with the flag off.
        new("buy-resale-bypass", Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            StartSalePrice: 500, Price: 500, AllowLandResell: false,
            Settings: new Settings(serverside_object_permissions: false)),
        // With no permissions module registered the handler-less
        // `Scene.Permissions.IsAdministrator` (911-923) answers true, and
        // CanResell passes with the flag off.
        new("buy-resale-no-permissions-module",
            Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            StartSalePrice: 500, Price: 500, AllowLandResell: false,
            NoPermissionsModule: true),
        // 1850-1852: a group buy needs the buyer's LandDeed power in the
        // group being bought for. A member with only LandSetSale refuses,
        // and the money half still charges.
        new("buy-group-without-deed", Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            StartSalePrice: 500, Price: 500, BuyGroupId: ParcelGroup.ToString(),
            BuyGroupOwned: true, Member: true,
            Powers: (ulong)GroupPowers.LandSetSale),
        // The member with the power buys for the group: the stored owner and
        // group are the group's, and the parcel is group-owned (751-754).
        new("buy-group-with-deed", Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            StartSalePrice: 500, Price: 500, BuyGroupId: ParcelGroup.ToString(),
            BuyGroupOwned: true, Member: true,
            Powers: (ulong)GroupPowers.LandDeed),
        // 1851: a zero group id refuses whatever the powers say.
        new("buy-group-zero-id", Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            StartSalePrice: 500, Price: 500, BuyGroupOwned: true, Member: true,
            Powers: (ulong)GroupPowers.LandDeed),
        // No membership at all is no powers (1880-1881).
        new("buy-group-not-member", Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            StartSalePrice: 500, Price: 500, BuyGroupId: ParcelGroup.ToString(),
            BuyGroupOwned: true),
        // A personal buy keeps the packet's group field: `GroupID` stores it
        // unconditionally (752) while the owner is the buyer (751) and the
        // parcel stays personal.
        new("buy-personal-keeps-packet-group", Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            StartSalePrice: 500, Price: 500, BuyGroupId: ParcelGroup.ToString()),
        // The row's "with no callback the flags stay false and nothing
        // transfers, including price 0": no money handler subscribed, the
        // land half admits, and the gate refuses on economyValidated.
        new("buy-no-money-module", Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            StartSalePrice: 500, Price: 500, MoneyModule: false),
        new("buy-no-money-module-price-zero", Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            Price: 0, MoneyModule: false),
        // TB220's first outcome: SellEnabled off refuses a priced buy —
        // `ValidateLandBuy` (708-718) returns without validating, and
        // `processLandBuy` leaves the debit at zero.
        new("buy-sell-disabled-price-positive",
            Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            StartSalePrice: 500, Price: 500, SellEnabled: false),
        // TB220's second outcome: the same module validates a price of 0,
        // debits it, and the gate's `<= 0` term admits it.
        new("buy-sell-disabled-price-zero", Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            Price: 0, SellEnabled: false),
        // The gate's coverage term from below: the stand-in validated and
        // debited one short, so `amountDebited >= parcelPrice` (1808) refuses.
        // The shipped module always debits the full price, so this shape is
        // the stand-in's.
        new("buy-standin-debit-short", Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            StartSalePrice: 500, Price: 500, MoneyModule: false,
            Money: new MoneyStandIn(true, 499)),
        // The stand-in's coverage term from above: debited exactly, the gate
        // admits.
        new("buy-standin-debit-exact", Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            StartSalePrice: 500, Price: 500, MoneyModule: false,
            Money: new MoneyStandIn(true, 500)),
        // The coverage term from above and the claim price's source: the
        // stand-in debits more than the price, the gate admits (700 >= 500),
        // and the recorded claim price is the packet's 500 — `UpdateLandSold`
        // is called with `e.parcelPrice` (LandManagementModule.cs 1817), not
        // the debit. The shipped module always debits the full price, so no
        // stored case of its own can tell the two apart; this one can.
        new("buy-standin-debit-over", Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            StartSalePrice: 500, Price: 500, MoneyModule: false,
            Money: new MoneyStandIn(true, 700)),
        // The mask at 760, bit by bit: a parcel carrying all four sale and
        // directory bits besides the default seven transfers, and the
        // recorded flags are exactly `0x2800204b` — every one of the four
        // cleared, so a transposed or dropped constant in the port's mask
        // leaves a bit the recording shows cleared. The `SellParcelObjects`
        // bit makes `UpdateLandSold` call `SellLandObjects` (767-768), which
        // returns at the missing BuySellModule (1872-1900; P5.38's).
        new("buy-clears-all-four-bits",
            Flags: BaseFlags | (uint)(ParcelFlags.ForSale | ParcelFlags.ForSaleObjects
                | ParcelFlags.SellParcelObjects | ParcelFlags.ShowDirectory),
            StartSalePrice: 500, Price: 500),
        // 1831-1836: the validate handler's lookup finds nothing and returns;
        // the money half still runs; the gate refuses on landValidated and
        // nothing stores.
        new("buy-missing-parcel", Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            StartSalePrice: 500, Price: 500, UnknownParcel: true),
        // 1810-1815 with 1829: the pre-validated buy passes the gate (the
        // stand-in validator marked it, the money half charged it) and the
        // transfer handler's own lookup finds nothing, so nothing stores.
        new("buy-missing-parcel-prevalidated", StartSalePrice: 500, Price: 500,
            UnknownParcel: true, PreValidated: true),
        // 1829's guard, observable: the stand-in marked the buy validated, so
        // the land module's handler skips — the parcel is not ForSale and the
        // price is short, and the buy transfers anyway.
        new("buy-prevalidated-guard-skips-validation", Flags: BaseFlags,
            StartSalePrice: 500, Price: 100, PreValidated: true),
    ];

    sealed class FixtureScene(RegionInfo info, IConfigSource config) : Scene(info)
    {
        protected override IConfigSource GetConfig() => config;
    }

    /// <summary>The mutable flags of one callback phase, as the recorder saw
    /// them.</summary>
    static object FlagsOf(EventManager.LandBuyArgs e) => new
    {
        landValidated = e.landValidated,
        parcelOwnerId = e.parcelOwnerID.ToString(),
        economyValidated = e.economyValidated,
        amountDebited = e.amountDebited,
        transactionId = e.transactionID,
    };

    static object Observe(Case c)
    {
        UUID actor = Buyer;
        UUID owner = c.OwnerId is null ? ParcelOwner : new UUID(c.OwnerId);
        UUID buyGroup = c.BuyGroupId is null ? UUID.Zero : new UUID(c.BuyGroupId);

        var info = new RegionInfo
        {
            RegionName = "Fixture",
            ScopeID = Scope,
            RegionSizeX = RegionSize,
            RegionSizeY = RegionSize,
        };
        info.EstateSettings.EstateOwner = EstateOwner;
        if (c.EstateManagers)
            info.EstateSettings.AddEstateManager(Manager);
        info.RegionSettings.AllowLandResell = c.AllowLandResell;

        var config = (c.Settings ?? new Settings()).Config();
        if (c.MoneyModule)
        {
            // What the shipped `[Economy]` section answers for the module:
            // no `economymodule` key keeps the module enabled (248-266), and
            // `SellEnabled` is the gate `ValidateLandBuy` (711) reads (283).
            var economy = config.AddConfig("Economy");
            economy.Set("SellEnabled", c.SellEnabled ? "true" : "false");
        }
        var scene = new FixtureScene(info, config);

        // The account service answers the owner's level for
        // `IsGridAdministrator` (641-660); the scene holds no presence, so
        // the account is the answer.
        scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>((m, a) =>
        {
            if (m != "GetUserAccount" || a.Length != 2)
                throw Unexpected(m);
            UUID asked = (UUID)a[1];
            return new UserAccount { UserLevel = asked == owner ? c.OwnerUserLevel : 0 };
        }));
        scene.RegisterModuleInterface<IGroupsModule>(InputProxy.For<IGroupsModule>((m, a) =>
        {
            if (m != "GetMembershipData" || a.Length != 2)
                throw Unexpected(m);
            // `HasGroupPowers` (1878-1882) asks the group being bought for.
            return c.Member && (UUID)a[0] == buyGroup
                ? new GroupMembershipData { GroupPowers = c.Powers }
                : null;
        }));

        if (!c.NoPermissionsModule)
        {
            var permissions = new DefaultPermissionsModule();
            permissions.Initialise(config);
            permissions.AddRegion(scene);
            if (scene.RequestModuleInterface<IPermissionsModule>() is null)
                throw new InvalidOperationException("DefaultPermissionsModule did not register");
        }

        // The pre-validated stand-in subscribes before the land module's
        // AddRegion (171), so it is first in the validate phase's invocation
        // list and 1829's guard sees its answer.
        if (c.PreValidated)
            scene.EventManager.OnValidateLandBuy += (sender, e) => e.landValidated = true;

        var module = new LandManagementModule();
        module.Initialise(config);
        module.AddRegion(scene);
        module.RegionLoaded(scene);
        if (!ReferenceEquals(scene.LandChannel, module))
            throw new InvalidOperationException("LandManagementModule did not register as the land channel");

        var land = new LandData
        {
            GlobalID = Id("c1"),
            Name = "Your Parcel",
            Description = "a stored description",
            OwnerID = owner,
            GroupID = c.GroupId is null ? UUID.Zero : new UUID(c.GroupId),
            IsGroupOwned = c.GroupOwned,
            SalePrice = c.StartSalePrice,
            AuthBuyerID = c.StartAuthBuyer is null ? UUID.Zero : new UUID(c.StartAuthBuyer),
            MediaURL = "https://example.test/stored",
            MusicURL = "https://example.test/stored-music",
            ClaimDate = 0,
        };
        if (c.Flags is { } flags)
            land.Flags = flags;

        var parcel = new LandObject(land, scene) { LandBitmap = Bitmap() };
        ILandObject added = module.AddLandObject(parcel);
        if (added is null)
            throw new InvalidOperationException("AddLandObject refused the parcel");
        // The constructor copies the LandData (LandObject.cs 325) and
        // AddLandObject assigns the copy's local id, so the seed the handlers
        // act on is the copy, not `land`.
        LandData seeded = added.LandData;
        int localId = c.UnknownParcel ? 99 : seeded.LocalID;
        int claimDateBefore = seeded.ClaimDate;
        var before = Record(seeded);

        // The shipped money module's two handlers, subscribed the way its
        // AddRegion (168-169) subscribes them.
        if (c.MoneyModule)
        {
            var money = new SampleMoneyModule();
            money.Initialise(config);
            var landBuy = typeof(EventManager.LandBuy);
            var validate = typeof(SampleMoneyModule).GetMethod(
                "ValidateLandBuy", BindingFlags.Instance | BindingFlags.NonPublic);
            var process = typeof(SampleMoneyModule).GetMethod(
                "processLandBuy", BindingFlags.Instance | BindingFlags.NonPublic);
            if (validate is null || process is null)
                throw new InvalidOperationException("SampleMoneyModule's handlers moved");
            scene.EventManager.OnValidateLandBuy +=
                (EventManager.LandBuy)Delegate.CreateDelegate(landBuy, money, validate);
            scene.EventManager.OnLandBuy +=
                (EventManager.LandBuy)Delegate.CreateDelegate(landBuy, money, process);
        }
        // The stand-in mirrors the module's split (708-728): the validate
        // phase's answer and the buy phase's debit. It supplies the gate's
        // inputs; the decision recorded is the land module's own.
        if (c.Money is { } stand)
        {
            scene.EventManager.OnValidateLandBuy += (sender, e) =>
            {
                if (stand.EconomyValidated)
                    e.economyValidated = true;
            };
            scene.EventManager.OnLandBuy += (sender, e) =>
            {
                if (e.economyValidated)
                    e.amountDebited = stand.AmountDebited;
            };
        }

        // The recorders subscribe last, so each sees its phase's end state.
        object afterValidate = null, afterBuy = null, afterTransfer = null;
        scene.EventManager.OnValidateLandBuy += (sender, e) => afterValidate = FlagsOf(e);
        scene.EventManager.OnLandBuy += (sender, e) => afterBuy = FlagsOf(e);
        scene.EventManager.OnLandBuyTransfer += (sender, e) => afterTransfer = FlagsOf(e);

        scene.ProcessParcelBuy(actor, buyGroup, c.Final, c.BuyGroupOwned,
            c.RemoveContribution, localId, c.Area, c.Price, false);

        // UpdateLandObject (252-275) replaces the land object's LandData, so
        // a transfer is a new object on the seeded one.
        LandData storedData = added.LandData;
        bool stored = !ReferenceEquals(storedData, seeded);
        return new
        {
            afterValidate,
            afterBuy,
            afterTransfer,
            storedLocalId = stored ? storedData.LocalID : -1,
            claimDateUpdated = storedData.ClaimDate != claimDateBefore,
            before,
            after = stored ? Record(storedData) : null,
        };
    }

    static bool[,] Bitmap()
    {
        int side = RegionSize / Constants.LandUnit;
        var bitmap = new bool[side, side];
        for (int y = 0; y < side; y++)
            for (int x = 0; x < side; x++)
                bitmap[x, y] = true;
        return bitmap;
    }

    /// <summary>One <c>LandData</c> as the recording carries it. The claim
    /// date is the epoch at the transfer and no fixture may pin it, so the
    /// case records whether it moved (<c>claimDateUpdated</c>) and the record
    /// omits it; every other field is the pin's value.</summary>
    static object Record(LandData land) => new
    {
        localId = land.LocalID,
        globalId = land.GlobalID.ToString(),
        name = land.Name,
        description = land.Description,
        ownerId = land.OwnerID.ToString(),
        groupId = land.GroupID.ToString(),
        isGroupOwned = land.IsGroupOwned,
        flags = land.Flags,
        category = (int)(sbyte)land.Category,
        status = (int)land.Status,
        salePrice = land.SalePrice,
        authBuyerId = land.AuthBuyerID.ToString(),
        claimPrice = land.ClaimPrice,
        landingType = (int)(byte)land.LandingType,
        userLocation = new[] { land.UserLocation.X, land.UserLocation.Y, land.UserLocation.Z },
        userLookAt = new[] { land.UserLookAt.X, land.UserLookAt.Y, land.UserLookAt.Z },
        musicUrl = land.MusicURL,
        mediaUrl = land.MediaURL,
        mediaId = land.MediaID.ToString(),
        mediaAutoScale = land.MediaAutoScale,
        mediaType = land.MediaType,
        mediaDescription = land.MediaDescription,
        mediaWidth = land.MediaWidth,
        mediaHeight = land.MediaHeight,
        mediaLoop = land.MediaLoop,
        obscureMedia = land.ObscureMedia,
        obscureMusic = land.ObscureMusic,
        passPrice = land.PassPrice,
        passHours = land.PassHours,
        dwell = land.Dwell,
        snapshotId = land.SnapshotID.ToString(),
        auctionId = land.AuctionID,
        otherCleanTime = land.OtherCleanTime,
        seeAvs = land.SeeAVs,
        anyAvSounds = land.AnyAVSounds,
        groupAvSounds = land.GroupAVSounds,
        area = land.Area,
        simwideArea = land.SimwideArea,
        access = land.ParcelAccessList.Select(entry => new
        {
            agentId = entry.AgentID.ToString(),
            flags = (uint)entry.Flags,
            expires = entry.Expires,
        }).ToArray(),
    };

    static Exception Unexpected(string method) =>
        new InvalidOperationException($"unexpected service call {method}");

    /// <summary>
    /// What <c>LandManagementModule.RegisterCommands</c> (2698-2716) puts on
    /// the console, which <c>AddRegion</c> (181) calls. In a bare process
    /// <c>MainConsole.Instance</c> is null and 2700 faults, so the oracle
    /// installs a stand-in that records instead of registering.
    /// </summary>
    static readonly List<string> ConsoleCommands = [];

    static void InstallConsole()
    {
        var commands = InputProxy.For<ICommands>((method, args) =>
        {
            if (method != "AddCommand" || args.Length < 3)
                throw Unexpected(method);
            ConsoleCommands.Add($"{args[0]} {args[2]}");
            return null;
        });
        MainConsole.Instance = InputProxy.For<ICommandConsole>((method, args) => method switch
        {
            "get_Commands" => commands,
            _ => throw Unexpected(method),
        });
    }

    static object Named(string name, Enum value) =>
        new { name, value = Convert.ToUInt32(value) };

    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: LandBuyOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        Culture.SetCurrentCulture();
        Culture.SetDefaultCurrentCulture();
        InstallConsole();
        string path = Path.GetFullPath(Path.Combine(args[1], "observations.json"));
        string json;
        int count;
        try
        {
            var rows = Cases.Select(input => new { input, observed = Observe(input) }).ToArray();
            count = rows.Length;
            var fixture = new
            {
                revision = args[3],
                regionSize = RegionSize,
                users = new
                {
                    scope = Scope.ToString(),
                    estateOwner = EstateOwner.ToString(),
                    manager = Manager.ToString(),
                    parcelOwner = ParcelOwner.ToString(),
                    buyer = Buyer.ToString(),
                    other = Other.ToString(),
                    parcelGroup = ParcelGroup.ToString(),
                    otherGroup = OtherGroup.ToString(),
                },
                // The masks and the enum values the handlers read and write,
                // named bit by bit and read off the package the pin binds, so
                // the port's constants are the pin's numbers and not a reading
                // of them. Every case carries the same four and two, so they
                // sit here once rather than in each record.
                numbers = new
                {
                    saleAndDirectory = new[]
                    {
                        Named("ForSale", ParcelFlags.ForSale),
                        Named("ForSaleObjects", ParcelFlags.ForSaleObjects),
                        Named("SellParcelObjects", ParcelFlags.SellParcelObjects),
                        Named("ShowDirectory", ParcelFlags.ShowDirectory),
                    },
                    powers = new[]
                    {
                        Named("LandDeed", GroupPowers.LandDeed),
                        Named("LandSetSale", GroupPowers.LandSetSale),
                    },
                    saleAndDirectoryMask = SaleAndDirectory,
                },
                // What the real AddRegion path registered: proof the run reached
                // RegisterCommands (181, 2700) rather than faulting there. Each
                // case registers the same commands, so the list is deduplicated.
                console = new { commands = ConsoleCommands.Distinct().ToArray() },
                cases = rows,
            };
            var options = new JsonSerializerOptions
            {
                WriteIndented = true,
                PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
            };
            json = JsonSerializer.Serialize(fixture, options).ReplaceLineEndings("\n") + "\n";
        }
        catch (Exception error)
        {
            Console.Error.WriteLine($"land-buy: {error}");
            return 1;
        }

        if (args[0] == "generate")
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            File.WriteAllText(path, json);
        }
        else
        {
            if (!File.Exists(path))
            {
                Console.Error.WriteLine($"land-buy: missing fixture {path}");
                return 1;
            }
            string storedText = File.ReadAllText(path).ReplaceLineEndings("\n");
            if (storedText != json)
            {
                Console.Error.WriteLine("land-buy: fixture differs from the pinned observation");
                return 1;
            }
        }
        Console.WriteLine($"land-buy: {count} cases {args[0]} passed");
        return 0;
    }
}

public class InputProxy : DispatchProxy
{
    Func<string, object[], object> read;

    public static T For<T>(Func<string, object[], object> read)
        where T : class
    {
        T proxy = Create<T, InputProxy>();
        ((InputProxy)(object)proxy).read = read;
        return proxy;
    }

    protected override object Invoke(MethodInfo method, object[] args) => read(method.Name, args);
}