// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Net;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.CoreModules.World.Permissions;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;

namespace Ferroan.ParcelJoinOracle;

/// <summary>
/// Observations of the pinned <c>LandManagementModule.Join</c>
/// (LandManagementModule.cs 1347-1414 at Pin10 7dbaf74dd6), its first gate
/// <c>JoinDivideAllowed</c> (1331-1336), the store it makes through
/// <c>performFinalLandJoin</c> (899-918) — the cell remap, the dwell sum at
/// 915, <c>removeLandObject</c> (834-869) and <c>UpdateLandObject</c>
/// (252-275) — and the two sends the method makes after it: the master's
/// <c>SendLandUpdateToAvatarsOverMe</c> (1412) and
/// <c>ForEachClient(SendParcelOverlay)</c> (1413).
/// </summary>
/// <remarks>
/// The scene is a real <c>Scene</c> over a real <c>RegionInfo</c>, the land
/// channel is the real <c>LandManagementModule</c> installed through
/// <c>Initialise</c> and <c>AddRegion</c> — the path that wires
/// <c>OnParcelPrimCountUpdate</c>, so the recount at 1157-1193 runs for real —
/// the permission decision is the real <c>DefaultPermissionsModule</c>, and
/// the parcels are the real <c>LandObject</c>s <c>AddLandObject</c> (739-828)
/// takes. Nothing here reimplements the decision.
/// <para>
/// The overlay is the pin's own: <c>SendParcelOverlay</c> (1429+) runs for
/// every client seated in the scene's <c>ClientManager</c>, and its bytes are
/// recorded as a digest per packet because the encoding itself is already
/// pinned by <c>fixtures/parcel-overlay</c>.
/// </para>
/// <para>
/// <c>SendLandUpdateToAvatarsOverMe</c> (1002-1026) fires
/// <c>TriggerParcelPrimCountUpdate</c> at 1009 — the recount the recorded
/// <c>SimwideArea</c> fields carry — and then iterates the scene graph's
/// roots, and no public path adds a root presence without a full login, so
/// the case's avatars are not in the graph and that loop body does not run
/// here. What it would send is recorded separately:
/// <c>SendLandProperties(0, false, 0, client)</c> — the call
/// <c>SendLandUpdateToClient</c> (995-999) makes — on each parcel the join
/// left in <c>m_landList</c>, through the same recording client. The
/// avatar-selection rule itself (1011-1023) is not observable in this
/// harness; see fixtures/parcel-join/README.md.
/// </para>
/// </remarks>
static class Program
{
    static UUID Id(string tail) => new("00000000-0000-4000-8000-" + tail.PadLeft(12, '0'));

    static readonly UUID Scope = Id("5c0be");
    static readonly UUID EstateOwner = Id("e1");
    static readonly UUID Manager = Id("e2");
    static readonly UUID ParcelOwner = Id("a1");
    static readonly UUID Stranger = Id("b1");
    /// <summary>
    /// `m_regionInfo.ObjectCapacity`, the clamp and the multiplier of both prim
    /// counts (`LandObject.cs` 448, 453-454, 473, 478-479). No case sets it, so
    /// the head records the figure the run actually used, read off the first
    /// case's own <c>RegionInfo</c>.
    /// </summary>
    static int? observed_capacity;

    static int ObjectCapacity => observed_capacity ?? new RegionInfo().ObjectCapacity;

    // The second recording client for the cases whose actor *is* the stranger:
    // `Scene.SeatClient` keys by agent id, so seating one id twice leaves the
    // first recorder hearing nothing and the overlay empty for a reason that has
    // nothing to do with the join.
    static readonly UUID OtherViewer = Id("b2");
    static readonly UUID ParcelGroup = Id("f1");

    const int RegionSize = 256;

    /// <summary>
    /// <c>LandData</c>'s own default flags (LandData.cs 60-64). Every case sets
    /// them explicitly, so the stored flags show what the join left instead of
    /// a zero. The for-sale case adds bit 2, which the overlay's type byte reads.
    /// </summary>
    const uint BaseFlags = 0x2800_204b;

    /// <summary>The `[Startup]` keys <c>DefaultPermissionsModule.Initialise</c> reads.</summary>
    record Settings(
        string permissionmodules = "DefaultPermissionsModule",
        bool serverside_object_permissions = true,
        bool allow_grid_gods = true,
        bool region_owner_is_god = false,
        bool region_manager_is_god = false,
        bool force_grid_gods_only = false,
        bool automatic_gods = false,
        bool implicit_gods = false,
        bool propagate_permissions = true)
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

    /// <summary>
    /// One parcel of the region before the join: a rectangle in whole metres,
    /// east and north exclusive, as <c>GetSquareLandBitmap</c> reads them, and
    /// the <c>LandData</c> the case stores in it.
    /// </summary>
    record Start(
        int West,
        int South,
        int East,
        int North,
        string Id = "c1",
        string OwnerId = null,
        string GroupId = null,
        bool GroupOwned = false,
        uint? Flags = null,
        float Dwell = 0f,
        byte LandingType = 2,
        float[] Location = null,
        float[] LookAt = null,
        string Name = null,
        int SalePrice = 0,
        int PassPrice = 0,
        float PassHours = 0f,
        string MusicUrl = null,
        int OtherCleanTime = 0);

    /// <summary>One observation input.</summary>
    record Case(
        string Id,
        // Who sends the packet. "owner", "estate-owner", "manager", "admin",
        // "stranger", or any of those plus "member".
        string Actor = "owner",
        bool Member = false,
        ulong Powers = 0,
        int UserLevel = 0,
        bool NoPermissionsModule = false,
        // RegionSettings.AllowLandJoinDivide, the first gate (1331-1336).
        bool AllowLandJoinDivide = true,
        bool EstateManagers = false,
        Start[] Parcels = null,
        // The selection, in whole metres: [west, east) x [south, north).
        int West = 0,
        int South = 0,
        int East = 0,
        int North = 0);

    static readonly Case[] Cases =
    [
        // The row's close: two same-owner halves of the region join into one.
        // The tie on area keeps the first sample (1367 is strict), so the
        // master is the west half, and it keeps its own global id — the join
        // creates nothing (1381-1382).
        new("two_same_owner_halves_join",
            Parcels: [Half(0), Half(128)], West: 0, South: 0, East: 256, North: 256),
        // The largest sample is the master, and it is not the first: the east
        // slab outareas the west, so the master is c2 and c1 is removed.
        new("the_largest_parcel_is_the_master",
            Parcels: [Slab(0, 64, "c1"), Slab(64, 256, "c2")],
            West: 0, South: 0, East: 256, North: 256),
        // Three parcels: the master is the last, and both earlier ones go.
        new("three_parcels_join_into_the_largest",
            Parcels: [Slab(0, 64, "c1"), Slab(64, 128, "c2"), Slab(128, 256, "c3")],
            West: 0, South: 0, East: 256, North: 256),
        // The dwell sum at 915 in f32: the master carries 2^24 and the slaves
        // add 1.0 then 2.0 in sample order. 2^24 + 1 rounds down to 2^24
        // (midpoint to even), so the pin stores 16777218; a port that summed
        // the slaves before the master would store 16777220.
        new("the_dwell_sums_in_the_pins_order",
            Parcels: [Slab(0, 64, "c1", Dwell: 1f), Slab(64, 128, "c2", Dwell: 2f),
                      Slab(128, 256, "c3", Dwell: 16777216f)],
            West: 0, South: 0, East: 256, North: 256),
        // 1378-1380: a selection that sampled one parcel, or none, returns.
        new("selection_over_one_parcel_returns",
            Parcels: [Half(0), Half(128)], West: 0, South: 0, East: 64, North: 256),
        new("empty_selection_returns",
            Parcels: [Half(0), Half(128)], West: 64, South: 64, East: 32, North: 32),
        // 1389-1394: a slave whose owner is not the master's returns the join.
        new("different_owners_return",
            Parcels: [Half(0), Half(128, OwnerId: Stranger.ToString())],
            West: 0, South: 0, East: 256, North: 256),
        // The owner check reads the sampled parcels only: a third parcel of
        // another owner outside the selection stands, cells and all, while
        // the two sampled join.
        new("an_unselected_parcel_of_another_owner_is_untouched",
            Parcels: [Slab(0, 64, "c1"), Slab(64, 192, "c2"),
                      Slab(192, 256, "c3", OwnerId: Stranger.ToString())],
            West: 0, South: 0, East: 192, North: 256),
        // The second gate: a stranger the parcel power refuses (1384-1389).
        new("a_stranger_is_refused_by_the_parcel_power",
            Actor: "stranger",
            Parcels: [Half(0), Half(128)], West: 0, South: 0, East: 256, North: 256),
        // The first gate, JoinDivideAllowed (1331-1336), with the region's
        // AllowLandJoinDivide off.
        new("gate_off_an_ordinary_owner_is_refused",
            Actor: "owner", AllowLandJoinDivide: false,
            Parcels: [Half(0), Half(128)], West: 0, South: 0, East: 256, North: 256),
        // Passing the first gate is not enough: TB233 drops allowManager, so
        // the estate owner who does not own the parcels is refused by
        // CanEditParcelProperties (1384-1389) whatever gate 1 answered.
        new("gate_off_the_estate_owner_is_refused_by_the_second_gate",
            Actor: "estate-owner", AllowLandJoinDivide: false,
            Parcels: [Half(0), Half(128)], West: 0, South: 0, East: 256, North: 256),
        new("gate_off_an_estate_manager_who_owns_it_is_admitted",
            Actor: "manager", AllowLandJoinDivide: false, EstateManagers: true,
            Parcels: [Half(0, OwnerId: Manager.ToString()),
                      Half(128, OwnerId: Manager.ToString())],
            West: 0, South: 0, East: 256, North: 256),
        // TB233 again: the same manager who does not own the parcels is
        // refused by the second gate after the first admitted them.
        new("gate_off_an_estate_manager_who_does_not_own_it_is_refused",
            Actor: "manager", AllowLandJoinDivide: false, EstateManagers: true,
            Parcels: [Half(0), Half(128)], West: 0, South: 0, East: 256, North: 256),
        new("gate_off_an_administrator_is_admitted",
            Actor: "admin", AllowLandJoinDivide: false, UserLevel: 200,
            Parcels: [Half(0), Half(128)], West: 0, South: 0, East: 256, North: 256),
        // The permissions module's absence answers both gates true
        // (Scene.Permissions.cs 911-923, 942-953).
        new("no_permissions_module_admits_a_stranger",
            Actor: "stranger", NoPermissionsModule: true, UserLevel: 0,
            Parcels: [Half(0), Half(128)], West: 0, South: 0, East: 256, North: 256),
        // The LandDivideJoin bit on group-owned parcels: a member holding it
        // passes the second gate, and the owner check reads the group, which
        // both parcels carry. P5.30 (Q752) closes the bit's own story; these
        // two record what the pin answers today.
        new("group_owned_member_holding_the_bit",
            Actor: "member", Member: true, Powers: 32768,
            Parcels: [GroupHalf(0), GroupHalf(128)],
            West: 0, South: 0, East: 256, North: 256),
        new("group_owned_member_without_the_bit",
            Actor: "member", Member: true, Powers: 16384,
            Parcels: [GroupHalf(0), GroupHalf(128)],
            West: 0, South: 0, East: 256, North: 256),
        // The two throws Join has no catch for: GetLandObject (1031-1038)
        // answers a point outside the region with an Exception, and a cell no
        // parcel holds with KeyNotFoundException at 1048 — the catch at
        // 1050-1053 takes IndexOutOfRangeException only. Both leave the
        // method with nothing stored, which is the whole observable the port's
        // refusal shares with them.
        new("start_outside_the_region_throws",
            Parcels: [Half(0), Half(128)], West: 300, South: 0, East: 400, North: 256),
        new("a_negative_start_throws",
            Parcels: [Half(0), Half(128)], West: -4, South: 0, East: 64, North: 256),
        new("a_cell_no_parcel_holds_throws",
            Parcels: [new(0, 0, 128, 256, "c1", ParcelOwner.ToString(), null, false, BaseFlags,
                            0f, 2, null, null, "West"),
                      new(128, 128, 256, 256, "c2", ParcelOwner.ToString(), null, false, BaseFlags,
                          0f, 2, null, null, "North East")],
            West: 0, South: 0, East: 256, North: 256),
        // The walk's own bounds, unlike the divide's pre-walk rectangle check:
        // the samples are what the region must hold, so a selection whose
        // bounds run past the edge joins as long as every sample lands on a
        // parcel — 2 m to 257 m samples 2, 6, ..., 254 on both axes, all
        // inside. A port that pre-checked the rectangle would refuse here.
        new("off_grid_bounds_still_join",
            Parcels: [Half(0), Half(128)], West: 2, South: 2, East: 257, North: 257),
        // And the merge takes each sampled parcel whole: the selection stops
        // at 192 m, but the east half joins entirely, so the master's area is
        // the region's 65536 and not the selection's 49152.
        new("the_join_takes_the_whole_of_each_sampled_parcel",
            Parcels: [Half(0), Half(128)], West: 0, South: 0, East: 192, North: 256),
        // The merge carries no slave field: the master keeps its own name and
        // prices, and the slave's fields leave with the parcel.
        new("the_slaves_fields_do_not_carry",
            Parcels: [Half(0, SalePrice: 500),
                      Half(128, SalePrice: 700, PassPrice: 25, PassHours: 48f,
                           MusicUrl: "https://example.test/east", OtherCleanTime: 900)],
            West: 0, South: 0, East: 256, North: 256),
        // The overlay's type byte follows the master over the merged cells:
        // the east half was for sale, so the stranger's recorded packets carry
        // the master's byte where the east cells were — a port that merged
        // flags, or left the slave's byte behind, digests differently for
        // that recipient.
        new("the_overlay_type_byte_follows_the_master",
            Parcels: [Half(0), Half(128, Flags: BaseFlags | 4)],
            West: 0, South: 0, East: 256, North: 256),
        // The walk's own axis order, which no case above can tell: they all
        // lay their parcels out as full-height vertical bands, where the pin's
        // x-outer walk (1357-1360) and a transposed y-outer one first-sample
        // the parcels in the same order. This 2x2 block of equal quadrants is
        // the layout where the two orders first-sample differently: x outer
        // walks the west column (c1 then c3) before the east column (c2 then
        // c4), so the slaves join in the order c3, c2, c4, while a y-outer
        // walk takes c2, c3, c4. The dwell sum at 915 is f32 and not
        // associative, and the master carries 2^24 (ulp 2.0): the pin's order
        // adds 2.0 then 1.0 — 2^24 + 3 is the midpoint that rounds to even,
        // 16777220 — then 4.0, and stores 16777224, while the transposed
        // order adds 1.0 first — 2^24 + 1 rounds down to 2^24 — and stores
        // 16777222. The tie on area keeps the first sample, c1, the master
        // under either order.
        new("the_axis_order_shows_in_the_two_by_two_block",
            Parcels: [Quad(0, 0, "c1", Dwell: 16777216f, Name: "South West"),
                      Quad(128, 0, "c2", Dwell: 1f, Name: "South East"),
                      Quad(0, 128, "c3", Dwell: 2f, Name: "North West"),
                      Quad(128, 128, "c4", Dwell: 4f, Name: "North East")],
            West: 0, South: 0, East: 256, North: 256),
    ];

    /// <summary>One of the two halves of the region, west of <paramref name="west"/>.</summary>
    static Start Half(
        int west,
        string OwnerId = null,
        uint? Flags = null,
        float Dwell = 0f,
        string Name = null,
        int SalePrice = 0,
        int PassPrice = 0,
        float PassHours = 0f,
        string MusicUrl = null,
        int OtherCleanTime = 0) =>
        new(west, 0, west + 128, RegionSize, west == 0 ? "c1" : "c2",
            OwnerId ?? ParcelOwner.ToString(), null, false, Flags ?? BaseFlags, Dwell, 2,
            null, null, Name ?? (west == 0 ? "West" : "East"), SalePrice, PassPrice, PassHours,
            MusicUrl, OtherCleanTime);

    /// <summary>A full-height slab [west, east) x [0, 256) with the id the case names.</summary>
    static Start Slab(
        int west,
        int east,
        string id,
        float Dwell = 0f,
        string OwnerId = null,
        uint? Flags = null,
        string Name = null,
        int SalePrice = 0,
        int PassPrice = 0,
        float PassHours = 0f,
        string MusicUrl = null,
        int OtherCleanTime = 0) =>
        new(west, 0, east, RegionSize, id, OwnerId ?? ParcelOwner.ToString(), null, false,
            Flags ?? BaseFlags, Dwell, 2, null, null, Name ?? "Slab", SalePrice, PassPrice,
            PassHours, MusicUrl, OtherCleanTime);

    /// <summary>
    /// A quadrant of the region's 2x2 block: [west, west + 128) x [south,
    /// south + 128) with the id, dwell and name the case names. The four
    /// quadrants of a block carry equal area, so a block is the layout that
    /// ties the master's selection and shows the walk's axis order in the
    /// slave list the dwell sum follows.
    /// </summary>
    static Start Quad(
        int west,
        int south,
        string id,
        float Dwell = 0f,
        string Name = null) =>
        new(west, south, west + 128, south + 128, id, ParcelOwner.ToString(), null, false,
            BaseFlags, Dwell, 2, null, null, Name ?? "Quad", 0, 0, 0f, null, 0);

    /// <summary>A group-owned half of the region, owner and group both the parcel group.</summary>
    static Start GroupHalf(int west) =>
        new(west, 0, west + 128, RegionSize, west == 0 ? "c1" : "c2", ParcelGroup.ToString(),
            ParcelGroup.ToString(), true, BaseFlags, 0f, 2, null, null,
            west == 0 ? "Group West" : "Group East");

    sealed class FixtureScene(RegionInfo info, IConfigSource config) : Scene(info)
    {
        protected override IConfigSource GetConfig() => config;

        /// <summary>
        /// Seat one client in the scene's <c>ClientManager</c>, the collection
        /// <c>ForEachClient</c> (Scene.cs 5957-5960) walks. It is a protected
        /// field of a concrete <c>ClientManager</c>, so a subclass is the only
        /// way in without a login.
        /// </summary>
        public void SeatClient(IClientAPI client) => m_clientManager.Add(client);
    }

    static object Observe(Case c)
    {
        UUID actor = ActorId(c.Actor);
        var info = new RegionInfo
        {
            RegionName = "Fixture",
            ScopeID = Scope,
            RegionSizeX = RegionSize,
            RegionSizeY = RegionSize,
        };
        observed_capacity ??= info.ObjectCapacity;
        info.EstateSettings.EstateOwner = EstateOwner;
        if (c.EstateManagers)
            info.EstateSettings.AddEstateManager(Manager);
        // RegionSettings.AllowLandJoinDivide, the first gate. The field
        // initializer is true (RegionSettings.cs 169); a case sets it to false
        // to read the estate and administrator terms.
        info.RegionSettings.AllowLandJoinDivide = c.AllowLandJoinDivide;

        var config = new Settings().Config();
        var scene = new FixtureScene(info, config);
        scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>((m, a) =>
            m == "GetUserAccount" && (UUID)a[0] == Scope && (UUID)a[1] == actor
                ? new UserAccount { UserLevel = c.UserLevel }
                : throw Unexpected(m)));
        scene.RegisterModuleInterface<IGroupsModule>(InputProxy.For<IGroupsModule>((m, a) =>
        {
            if (m != "GetMembershipData" || a.Length != 2)
                throw Unexpected(m);
            return c.Member && MemberOf(c, (UUID)a[0])
                ? new GroupMembershipData { GroupPowers = c.Powers }
                : null;
        }));

        if (!c.NoPermissionsModule)
        {
            var module = new DefaultPermissionsModule();
            module.Initialise(config);
            module.AddRegion(scene);
            if (scene.RequestModuleInterface<IPermissionsModule>() != module)
                throw new InvalidOperationException("DefaultPermissionsModule did not register");
        }

        // LandManagementModule.AddRegion ends in RegisterCommands (2698+),
        // which reads MainConsole.Instance.Commands. A stub console stands in:
        // the commands the module registers are P5.12a's (Q703), not this row's.
        var commands = InputProxy.For<ICommands>((m, _) =>
            m.StartsWith("AddCommand", StringComparison.Ordinal) ? null : Unexpected(m));
        MainConsole.Instance = InputProxy.For<ICommandConsole>((m, _) =>
            m == "get_Commands" ? commands : Unexpected(m));

        // The prim count module a real region installs, and it has to go in
        // before the land module: AddLandObject (750-751) takes each parcel's
        // counts from m_primCountModule, and with none registered PrimCounts
        // stays null, so FinalizeLandPrimCountUpdate (1184) fails on
        // p.PrimCounts.Total inside the event manager's per-delegate catch
        // (EventManager.cs 1454-1464) and SimwideArea never moves. The region
        // holds no prims here, so every count the module answers is zero.
        var prims = new PrimCountModule();
        prims.Initialise(config);
        prims.AddRegion(scene);

        var land = new LandManagementModule();
        land.Initialise(config);
        land.AddRegion(scene);
        // RegionLoaded, not AddRegion, is where the module takes its
        // m_primCountModule (188), so without this call every parcel's
        // PrimCounts stays null and FinalizeLandPrimCountUpdate (1184) fails on
        // p.PrimCounts.Total inside the event manager's per-delegate catch
        // (EventManager.cs 1454-1464) — SimwideArea would never move and the
        // recount at 1157-1193 would be unobservable.
        land.RegionLoaded(scene);

        foreach (Start start in c.Parcels ?? [])
        {
            var data = new LandData
            {
                GlobalID = Id(start.Id),
                Name = start.Name ?? "Your Parcel",
                Description = "",
                OwnerID = new UUID(start.OwnerId ?? ParcelOwner.ToString()),
                GroupID = start.GroupId is null ? UUID.Zero : new UUID(start.GroupId),
                IsGroupOwned = start.GroupOwned,
                Flags = start.Flags ?? BaseFlags,
                Dwell = start.Dwell,
                LandingType = start.LandingType,
                OtherCleanTime = start.OtherCleanTime,
                SalePrice = start.SalePrice,
                PassPrice = start.PassPrice,
                PassHours = start.PassHours,
                MusicURL = start.MusicUrl ?? "",
                SeeAVs = true,
                AnyAVSounds = true,
                GroupAVSounds = true,
            };
            if (start.Location is { Length: 3 } at)
                data.UserLocation = new Vector3(at[0], at[1], at[2]);
            if (start.LookAt is { Length: 3 } look)
                data.UserLookAt = new Vector3(look[0], look[1], look[2]);
            // AddLandObject (739-828) takes the local id from
            // m_lastLandLocalID and ForceUpdateLandInfo recounts the area from
            // the bitmap, so neither is set here.
            land.AddLandObject(new LandObject(data, scene) { LandBitmap = Bitmap(start) });
        }

        // Two recording clients: the actor and a stranger, so the overlay's
        // per-recipient type byte is observable for both. The two ids must differ:
        // "admin", "member" and "stranger" all send as the stranger (`ActorId` below), and
        // a second seat under the same agent id replaces the first, leaving the
        // actor's recorder with no overlay at all.
        var recorded = new List<ClientRecorder>();
        foreach (UUID client in new[] { actor, actor == Stranger ? OtherViewer : Stranger })
            recorded.Add(Seat(scene, client, 24000 + recorded.Count,
                group => c.Member && MemberOf(c, group)));

        string failure = null;
        string failureMessage = null;
        try
        {
            land.Join(c.West, c.South, c.East, c.North, actor);
        }
        catch (Exception error)
        {
            failure = error.GetType().Name;
            // The type alone does not say which call threw: the out-of-region
            // Exception (1031-1038) and the unowned cell's KeyNotFoundException
            // (1048) leave Join the same way, and the message names the point.
            failureMessage = error.Message;
        }

        var parcels = ReadLandList(land);
        var gridRuns = ReadGrid(land);

        // What SendLandUpdateToClient (995-999) sends for each parcel the join
        // left: SendLandProperties(0, false, 0, client). The one call the
        // method makes is at 1412 (the master), and it reaches this same call
        // through SendLandUpdateToAvatarsOverMe. It is made here for every
        // parcel rather than observed there because the avatar loop has no
        // root to walk; the arguments it records are the parcel's and the
        // region's, not the client's, so one client answers for all.
        var elements = new List<object>();
        foreach (LandObject parcel in parcels.Values.OrderBy(parcel => parcel.LandData.LocalID))
        {
            recorded[0].Clear();
            parcel.SendLandProperties(0, false, 0, recorded[0].Api);
            elements.Add(recorded[0].Take());
        }

        int startCount = c.Parcels?.Length ?? 0;
        return new
        {
            id = c.Id,
            actor = c.Actor,
            selection = new[] { c.West, c.South, c.East, c.North },
            // Whether the join stored: m_landList shrank, so at least one
            // parcel was removed. It is not the same as "the join succeeded":
            // an exception raised by the sends at 1412-1413 leaves the store
            // written, and `threw` says so.
            stored = parcels.Count < startCount,
            lastLocalId = parcels.Count == 0 ? -1 : parcels.Keys.Max(),
            threw = failure,
            threwMessage = failureMessage,
            localIds = parcels.Keys.OrderBy(key => key).ToArray(),
            // Every survivor carries the global id the case named: the join
            // creates nothing (1381-1382), so unlike the divide there is no
            // fresh UUID.Random() draw to stand in for.
            parcels = parcels.Values
                .OrderBy(parcel => parcel.LandData.LocalID)
                .Select(parcel => Record(parcel.LandData))
                .ToArray(),
            // The cell map after the join, run-length encoded in row-major
            // order as [local id, count] pairs. Zero is a cell no parcel holds.
            gridRuns,
            overlay = recorded.Select(client => client.Overlay()).ToArray(),
            properties = elements.ToArray(),
        };
    }

    /// <summary>
    /// One recording client and the sends it took. <paramref name="group_member"/>
    /// answers the overlay's group term: <c>SendParcelOverlay</c> (1479) reads
    /// <c>remote_client.IsGroupMember</c> for a group-owned parcel's cell, which
    /// is the viewer's own membership cache standing in for the groups module.
    /// </summary>
    sealed class ClientRecorder(UUID agent, int port, Func<UUID, bool> group_member)
    {
        readonly List<(int Sequence, string Digest)> overlays = [];
        List<object> elements = [];

        public IClientAPI Api => InputProxy.For<IClientAPI>((m, a) => m switch
        {
            "get_AgentId" => agent,
            // ClientManager.Add (ClientManager.cs 73-83) keys the client by
            // both its id and its endpoint, and ForEachClient walks the id
            // dictionary, so the two recorders need distinct endpoints for the
            // endpoint dictionary not to lose one.
            "get_RemoteEndPoint" => new IPEndPoint(IPAddress.Loopback, port),
            // LandManagementModule.cs 1479, the overlay's group type byte.
            "IsGroupMember" => group_member((UUID)a[0]),
            "get_SceneAgent" => InputProxy.For<ISceneAgent>((n, _) => n switch
            {
                "get_PresenceType" => PresenceType.User,
                "get_IsNPC" => false,
                "get_IsChildAgent" => false,
                // SendLandProperties writes Invulnerable (489-493) before it
                // reads PresenceType (495).
                "set_Invulnerable" => null,
                _ => throw Unexpected("ISceneAgent." + n),
            }),
            "SendLandParcelOverlay" => Record(a),
            "SendLandProperties" => Element(a),
            _ => throw Unexpected(m),
        });

        object Record(object[] a)
        {
            var bytes = (byte[])a[0];
            overlays.Add(((int)a[1], Convert.ToHexString(SHA256.HashData(bytes))));
            return null;
        }

        object Element(object[] a)
        {
            elements.Add(new
            {
                sequenceId = (int)a[0],
                snapSelection = (bool)a[1],
                requestResult = (int)a[2],
                localId = ((ILandObject)a[3]).LandData.LocalID,
                objectBonus = (float)a[4],
                maxPrims = (int)a[5],
                simMaxPrims = (int)a[6],
                regionFlags = (uint)a[7],
            });
            return null;
        }

        public void Clear() => elements = [];

        public object Take() => elements.Count == 0 ? new { sent = false } : elements[0];

        public object Overlay() => new
        {
            packets = overlays.Select(pair => new { sequence = pair.Sequence, sha256 = pair.Digest }).ToArray(),
        };
    }

    static ClientRecorder Seat(FixtureScene scene, UUID agent, int port, Func<UUID, bool> group_member)
    {
        var recorder = new ClientRecorder(agent, port, group_member);
        scene.SeatClient(recorder.Api);
        return recorder;
    }

    static bool MemberOf(Case c, UUID group) =>
        (c.Parcels ?? []).Any(start => start.GroupId is not null && new UUID(start.GroupId) == group);

    /// <summary>
    /// The id each actor name sends. "admin" is the stranger with a grid level
    /// of 200, which <c>IsGridAdministrator</c> (PermissionsModule.cs 641-660)
    /// reads from the account service when there is no scene presence.
    /// </summary>
    static UUID ActorId(string actor) => actor switch
    {
        "owner" => ParcelOwner,
        "estate-owner" => EstateOwner,
        "manager" => Manager,
        "stranger" => Stranger,
        "admin" => Stranger,
        "member" => Stranger,
        _ => throw new InvalidOperationException($"unknown actor {actor}"),
    };

    /// <summary>
    /// The parcel's bitmap: true over the cells the rectangle covers, east and
    /// north exclusive after the division by <c>Constants.LandUnit</c>, which
    /// is what <c>ModifyLandBitmapSquare</c> (1391-1398) does.
    /// </summary>
    static bool[,] Bitmap(Start start)
    {
        int side = RegionSize / Constants.LandUnit;
        var bitmap = new bool[side, side];
        int west = start.West / Constants.LandUnit;
        int east = start.East / Constants.LandUnit;
        int south = start.South / Constants.LandUnit;
        int north = start.North / Constants.LandUnit;
        for (int x = Math.Max(0, west); x < Math.Min(side, east); x++)
            for (int y = Math.Max(0, south); y < Math.Min(side, north); y++)
                bitmap[x, y] = true;
        return bitmap;
    }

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
        area = land.Area,
        // SetLandBitmap (1342-1346) ends in ForceUpdateLandInfo, which
        // recomputes the box through UpdateGeometryValues (1203-1331), so the
        // master carries the union's box after the merge. The Z is zero here:
        // FixtureScene loads no Heightmap, and 1306-1309 and 1324-1327 answer
        // zero when the scene has none.
        aabbMin = new[] { land.AABBMin.X, land.AABBMin.Y, land.AABBMin.Z },
        aabbMax = new[] { land.AABBMax.X, land.AABBMax.Y, land.AABBMax.Z },
        simwideArea = land.SimwideArea,
        dwell = land.Dwell,
        landingType = land.LandingType,
        userLocation = new[] { land.UserLocation.X, land.UserLocation.Y, land.UserLocation.Z },
        userLookAt = new[] { land.UserLookAt.X, land.UserLookAt.Y, land.UserLookAt.Z },
        salePrice = land.SalePrice,
        passPrice = land.PassPrice,
        passHours = land.PassHours,
        musicUrl = land.MusicURL,
        otherCleanTime = land.OtherCleanTime,
        seeAvs = land.SeeAVs,
        anyAvSounds = land.AnyAVSounds,
        groupAvSounds = land.GroupAVSounds,
        category = (int)(sbyte)land.Category,
    };

    static readonly FieldInfo LandListField = typeof(LandManagementModule)
        .GetField("m_landList", BindingFlags.Instance | BindingFlags.NonPublic)!;
    static readonly FieldInfo LandIdListField = typeof(LandManagementModule)
        .GetField("m_landIDList", BindingFlags.Instance | BindingFlags.NonPublic)!;

    /// <summary>
    /// <c>m_landList</c>, the dictionary <c>Join</c> reads and writes. Private,
    /// and no public accessor enumerates it. <c>removeLandObject</c> (834-869)
    /// takes the slave's key out, so the survivors are the parcel count the
    /// <c>stored</c> field reads.
    /// </summary>
    static Dictionary<int, LandObject> ReadLandList(LandManagementModule land)
    {
        var map = (System.Collections.IDictionary)LandListField.GetValue(land)!;
        var stored = new Dictionary<int, LandObject>();
        foreach (var key in map.Keys)
            stored[(int)key] = (LandObject)map[key]!;
        return stored;
    }

    /// <summary>
    /// <c>m_landIDList</c>, the cell map: one local id per 4 m cell, zero where
    /// no parcel holds it. Both the wire bitmap and the viewer overlay read it.
    /// <para>
    /// Recorded run-length encoded in row-major order — one
    /// <c>[local id, count]</c> pair per run of equal cells, the first run the
    /// cell at (0, 0) — because 4,096 cells a case as rows is a dump and the
    /// brief asks for a small fixture. The encoding keeps every cell, so a
    /// difference still localises to a run.
    /// </para>
    /// </summary>
    static int[][] ReadGrid(LandManagementModule land)
    {
        var grid = (int[,])LandIdListField.GetValue(land)!;
        int width = grid.GetLength(0);
        int height = grid.GetLength(1);
        if (width == 0 || height == 0)
            return [];
        var runs = new List<int[]>();
        int current = grid[0, 0];
        int count = 0;
        for (int y = 0; y < height; y++)
        {
            for (int x = 0; x < width; x++)
            {
                int cell = grid[x, y];
                if (cell == current)
                {
                    count++;
                    continue;
                }
                runs.Add([current, count]);
                current = cell;
                count = 1;
            }
        }
        runs.Add([current, count]);
        return runs.ToArray();
    }

    static Exception Unexpected(string method) =>
        new InvalidOperationException($"unexpected service call {method}");

    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: ParcelJoinOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        Culture.SetCurrentCulture();
        Culture.SetDefaultCurrentCulture();
        string path = Path.GetFullPath(Path.Combine(args[1], "observations.json"));
        string json;
        int count;
        try
        {
            var rows = Cases.Select(input => new { input, observed = Observe(input) }).ToArray();
            count = rows.Length;
            var defaults = new Settings();
            var fixture = new
            {
                revision = args[3],
                regionSize = RegionSize,
                objectCapacity = ObjectCapacity,
                // The bit Join asks CanEditParcelProperties for (1384), read
                // out of OpenMetaverse.GroupPowers. The enum is not in the
                // pin's source; it lives in the UtopiaSkye.OpenMetaverse
                // 1.2.9 assembly this project resolves. The two group cases
                // discriminate the bit too — one holding it is admitted and
                // one holding 16384 is refused — but this is the reading, so a
                // wrong constant reddens the replay directly instead of
                // through a case chosen from it.
                landDivideJoin = (ulong)GroupPowers.LandDivideJoin,
                users = new
                {
                    scope = Scope.ToString(),
                    estateOwner = EstateOwner.ToString(),
                    manager = Manager.ToString(),
                    parcelOwner = ParcelOwner.ToString(),
                    stranger = Stranger.ToString(),
                    otherViewer = OtherViewer.ToString(),
                    parcelGroup = ParcelGroup.ToString(),
                },
                // The permission settings every case runs under, read from the
                // defaults Observe installs rather than repeated here: the
                // mode fold and IsGridAdministrator (PermissionsModule.cs
                // 641-660) read these five, and no case overrides them.
                settings = new
                {
                    serversideObjectPermissions = defaults.serverside_object_permissions,
                    allowGridGods = defaults.allow_grid_gods,
                    regionOwnerIsGod = defaults.region_owner_is_god,
                    regionManagerIsGod = defaults.region_manager_is_god,
                    forceGridGodsOnly = defaults.force_grid_gods_only,
                },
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
            Console.Error.WriteLine($"parcel-join: {error}");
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
                Console.Error.WriteLine($"parcel-join: missing fixture {path}");
                return 1;
            }
            string storedText = File.ReadAllText(path).ReplaceLineEndings("\n");
            if (storedText != json)
            {
                Console.Error.WriteLine("parcel-join: fixture differs from the pinned observation");
                return 1;
            }
        }
        Console.WriteLine($"parcel-join: {count} cases {args[0]} passed");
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