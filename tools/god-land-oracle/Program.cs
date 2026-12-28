// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Net;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Framework.Console;
using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.CoreModules.World.Permissions;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;

namespace Ferroan.GodLandOracle;

/// <summary>
/// Observations of the two god parcel handlers the pin's
/// <c>LandManagementModule</c> answers:
/// <c>ClientOnParcelGodForceOwner</c> (LandManagementModule.cs 1729-1747) and
/// <c>ClientOnParcelGodMark</c> (2392-2488), at Pin10 7dbaf74dd6 — and, in the
/// <c>landConsole</c> group, of the module's own console commands: what
/// <c>HandleShowCommand</c> (2737-2768) writes for each of its four legs, and the
/// four OpenMetaverse enum name tables its two report builders print.
/// </summary>
/// <remarks>
/// The scene is a real <c>Scene</c> over a real <c>RegionInfo</c>, the land
/// channel is the real <c>LandManagementModule</c> wired the way
/// <c>ServicesConnectorModule</c> wires it (<c>Initialise</c>, <c>AddRegion</c>,
/// <c>RegionLoaded</c>), the permission decision is the real
/// <c>DefaultPermissionsModule</c>, and the parcels are real <c>LandObject</c>s
/// added through the module's own <c>AddLandObject</c> (739). Every client the
/// region holds is a recording proxy, so <c>ForEachClient(SendParcelOverlay)</c>
/// (1746, 2486) and <c>SendLandUpdateToClient</c> (1747, 2487) run the pin's own
/// code and the recording reads what each client was handed. Nothing here
/// reimplements a decision.
/// <para>
/// The mark's presence is a stand-in: <c>RuntimeHelpers.GetUninitializedObject</c>
/// over a real <c>ScenePresence</c> carrying the gate booleans the case names.
/// 2394-2402 reads five of its properties and calls no method on it —
/// <c>IsChildAgent</c> (<c>ScenePresence.cs</c> 1001), <c>IsDeleted</c>
/// (<c>EntityBase.cs</c> 90), <c>IsInTransit</c> (1120) and <c>IsNPC</c> (118) at
/// 2396-2397, <c>IsGod</c> (126) at 2398 — so the gate is the pin's own test and
/// everything the gate admits (2432-2488) is the pin's own code. The stand-in
/// supplies three of the five; where a real presence gets them is the
/// <c>GodController</c>'s business, which is not this row's subject.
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
    static readonly UUID ForcedOwner = Id("a2");
    static readonly UUID GodOwner = Id("c0");
    static readonly UUID GodGroup = Id("f0");
    static readonly UUID Observer = Id("b9");
    static readonly UUID NpcAgent = Id("b8");

    const int RegionSize = 256;

    /// <summary>
    /// <c>LandData</c>'s own default flags (LandData.cs 60-64), the same seven
    /// bits the god mark writes at 2440-2444. Every case sets them, so the
    /// recorded flags show what the two handlers leave rather than a zero.
    /// </summary>
    const uint BaseFlags = 0x2800_204b;

    /// <summary>
    /// What a resident's edited parcel holds: <see cref="BaseFlags"/>, the four
    /// sale and directory bits, and three bits neither mask names. The three
    /// passing marks seed it. Over a parcel that already holds the seven the
    /// flag write at 2440-2444 stores what is already there, and a port that
    /// dropped the write would record the same number; the mark overwrites the
    /// flags rather than clearing them, so the seven bits outside
    /// <see cref="GodMarkFlags"/> all move and the seven inside stay.
    /// </summary>
    const uint EditedFlags = BaseFlags | SaleAndDirectory
        | (uint)(ParcelFlags.AllowTerraform | ParcelFlags.AllowDamage | ParcelFlags.SoundLocal);

    /// <summary>Every bit <c>ClientOnParcelGodForceOwner</c> clears (1744).</summary>
    const uint SaleAndDirectory = (uint)(ParcelFlags.ForSale | ParcelFlags.ForSaleObjects
        | ParcelFlags.SellParcelObjects | ParcelFlags.ShowDirectory);

    /// <summary>
    /// The seven bits <c>ClientOnParcelGodMark</c> writes as the whole flag set
    /// (2440-2444). <c>LandData</c>'s own field initialisers (60-64) are the
    /// same seven, which is why the recorded default and the recorded reset
    /// agree; the recording carries both numbers so a port that substituted a
    /// different set is caught even where the parcel started clean.
    /// </summary>
    const uint GodMarkFlags = (uint)(ParcelFlags.AllowFly | ParcelFlags.AllowLandmark
        | ParcelFlags.AllowAPrimitiveEntry | ParcelFlags.AllowDeedToGroup
        | ParcelFlags.CreateObjects | ParcelFlags.AllowOtherScripts
        | ParcelFlags.AllowVoiceChat);

    /// <summary>The `[Startup]` and `[Permissions]` keys the two modules read.</summary>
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

    /// <summary>One observation input.</summary>
    record Case(
        string Id,
        // True runs ClientOnParcelGodMark, false ClientOnParcelGodForceOwner.
        bool Mark = false,
        // Who sends the packet. "god" is the stranger with a grid level of
        // UserLevel, "owner" the parcel's own owner, "estate-owner", "manager"
        // and "stranger" the ids below.
        string Actor = "god",
        int UserLevel = 200,
        // The force owner's new owner id; null sends UUID.Zero.
        string NewOwnerId = null,
        // The mark's presence gates (2394-2397).
        bool NoPresence = false,
        bool ChildAgent = false,
        bool Npc = false,
        bool PresenceGod = false,
        // The mark's [LandManagement] section (135-149). NoSection leaves the
        // whole section out, which is what the shipped region ships.
        bool NoSection = false,
        string GodOwner = null,
        string GodGroup = null,
        string GodName = null,
        // Whether the two existence tests answer (2417-2424).
        bool AccountExists = false,
        bool GroupExists = false,
        bool NoGroupsModule = false,
        // Whether the recording clients answer `IsGroupMember` true.
        // `SendParcelOverlay` asks it of every client over a group-owned
        // parcel the client does not own (1479), and the answer is the
        // overlay's owned-by-group byte. The groups service is not wired into
        // this oracle, so the case answers the question as one bit.
        bool GroupMember = false,
        // The parcel before the call.
        bool GroupOwned = false,
        string GroupId = null,
        string OwnerId = null,
        uint? Flags = null,
        string StartName = "Your Parcel",
        int StartSalePrice = 0,
        string StartAuthBuyer = null,
        int StartPassPrice = 0,
        float StartPassHours = 0,
        float StartDwell = 0,
        bool StartSeeAvs = false,
        int StartOtherCleanTime = 0,
        bool StartObscureMusic = false,
        bool StartObscureMedia = false,
        bool HasBan = false,
        // Put `Manager` in the estate's manager list (625-626 asks it).
        bool EstateManagers = false,
        // Ask for a local id the region does not hold (1737-1738, 2414-2415).
        bool UnknownParcel = false,
        Settings Settings = null);

    static readonly Case[] Cases =
    [
        // ---- force owner (1729-1747) ----
        // The row's first close: a god force-owners a group-owned, for-sale,
        // listed parcel. Group clears, group-owned clears, the four sale and
        // directory bits clear, the owner becomes the packet's, the overlay
        // reaches every client and the properties reach the god alone.
        new("force-owner-clears-group-sale-and-directory",
            Flags: BaseFlags | SaleAndDirectory, GroupOwned: true,
            GroupId: GodGroup.ToString(), OwnerId: GodGroup.ToString(),
            StartSalePrice: 500, StartAuthBuyer: Stranger.ToString(),
            StartPassPrice: 8, StartPassHours: 3, StartSeeAvs: true,
            StartOtherCleanTime: 12, StartObscureMusic: true, StartObscureMedia: true,
            HasBan: true, NewOwnerId: ForcedOwner.ToString()),
        // A god force-owners a parcel that is not for sale and not listed: the
        // mask clears nothing, so the recorded flags equal the base and a port
        // that wrote the four bits on instead of clearing them is caught here
        // and not only above.
        new("force-owner-on-a-quiet-parcel", Flags: BaseFlags,
            NewOwnerId: ForcedOwner.ToString()),
        // The zero owner id is stored as the packet sent it: the handler has no
        // nil test (1741), so a god forcing a parcel to UUID.Zero stores Zero.
        new("force-owner-to-zero", Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            NewOwnerId: null),
        // Permissions.IsGod refuses: nothing is stored and nothing is sent.
        // The stranger holds no grid level, so IsAdministrator (617-631) is
        // false and 1731-1732 returns before the land lookup.
        new("force-owner-refuses-a-nongod", Actor: "stranger", UserLevel: 0,
            Flags: BaseFlags | SaleAndDirectory, NewOwnerId: ForcedOwner.ToString()),
        // The same stranger under `serverside_object_permissions = false`, which
        // is what sets `m_bypassPermissions` (158): `IsGridAdministrator` (640-643)
        // then returns `m_bypassPermissionsValue` before any rule, and that value
        // is true from the field initializer (81-82) and only the console changes
        // it (483-485). `IsAdministrator`'s own nil check (619-620) still comes
        // first, so a non-nil stranger is admitted and 1741 moves the parcel.
        new("force-owner-under-bypass-admits-a-stranger", Actor: "stranger",
            UserLevel: 0, Flags: BaseFlags | SaleAndDirectory,
            Settings: new Settings(serverside_object_permissions: false),
            NewOwnerId: ForcedOwner.ToString()),
        // The estate owner at grid level 0, admitted only by
        // `IsAdministrator`'s first rule (622-623), which the
        // `region_owner_is_god` key turns on. The stock section leaves the key
        // off, so the twin below is refused by the same handler: the gate is
        // not only the grid level, and an earlier draft of this case named
        // "admits" while the observation refused it.
        new("force-owner-admits-the-estate-owner", Actor: "estate-owner",
            UserLevel: 0, Flags: BaseFlags | (uint)ParcelFlags.ForSale,
            Settings: new Settings(region_owner_is_god: true),
            NewOwnerId: ForcedOwner.ToString()),
        // The same estate owner with the key off: `IsGridAdministrator` (628)
        // needs the level, which is 0 here, so 1731-1732 returns.
        new("force-owner-refuses-the-estate-owner", Actor: "estate-owner",
            UserLevel: 0, Flags: BaseFlags | SaleAndDirectory,
            NewOwnerId: ForcedOwner.ToString()),
        // The estate manager at grid level 0, admitted by the second rule
        // (625-626), which `region_manager_is_god` turns on.
        new("force-owner-admits-the-estate-manager", Actor: "manager",
            UserLevel: 0, EstateManagers: true, Flags: BaseFlags,
            Settings: new Settings(region_manager_is_god: true),
            NewOwnerId: ForcedOwner.ToString()),
        // An unknown local id: TryGetValue's false branch (1737-1738).
        new("force-owner-an-unknown-parcel", Flags: BaseFlags,
            NewOwnerId: ForcedOwner.ToString(), UnknownParcel: true),
        // ---- god mark (2392-2488) ----
        // The row's second close: anyone else gets the misspelled alert and
        // nothing else happens.
        new("mark-a-nongod-is-denied", Mark: true, Actor: "stranger", UserLevel: 0,
            PresenceGod: false, Flags: BaseFlags | SaleAndDirectory,
            GodOwner: GodOwner.ToString(), AccountExists: true),
        // The twin under the bypassed section: 2398 reads `sp.IsGod`, the
        // GodController's flag, which its constructor fills from the mode keys
        // it reads itself (GodController.cs 74-126) and which the permissions
        // module's bypass does not touch. So the section that admits the
        // stranger's force owner above still denies this mark.
        new("mark-under-bypass-is-still-denied", Mark: true, Actor: "stranger",
            UserLevel: 0, PresenceGod: false, Flags: BaseFlags | SaleAndDirectory,
            GodOwner: GodOwner.ToString(), AccountExists: true,
            Settings: new Settings(serverside_object_permissions: false)),
        // A presence the scene does not hold (2394-2395): silent, no alert.
        new("mark-without-a-presence-is-silent", Mark: true, NoPresence: true,
            PresenceGod: true, GodOwner: GodOwner.ToString(), AccountExists: true),
        // A child agent, an NPC and a deleted presence all take 2396-2397.
        new("mark-a-child-agent-is-silent", Mark: true, ChildAgent: true,
            PresenceGod: true, GodOwner: GodOwner.ToString(), AccountExists: true),
        new("mark-an-npc-is-silent", Mark: true, Npc: true,
            PresenceGod: true, GodOwner: GodOwner.ToString(), AccountExists: true),
        // The row's third close: a god, a parcel that exists, and neither the
        // configured owner nor the configured group. The shipped region ships
        // no [LandManagement] section at all, so that is its own case.
        new("mark-without-a-configured-owner-or-group", Mark: true, PresenceGod: true,
            Flags: BaseFlags | SaleAndDirectory),
        new("mark-without-a-landmanagement-section", Mark: true, PresenceGod: true,
            NoSection: true, Flags: BaseFlags | SaleAndDirectory),
        // A configured owner whose account does not exist is not a valid owner
        // (2417), and a configured group whose record does not exist is not a
        // valid group (2420-2424): both still reach the ini alert.
        new("mark-with-a-configured-owner-that-has-no-account", Mark: true,
            PresenceGod: true, GodOwner: GodOwner.ToString(), AccountExists: false,
            Flags: BaseFlags | SaleAndDirectory),
        new("mark-with-a-configured-group-that-has-no-record", Mark: true,
            PresenceGod: true, GodGroup: GodGroup.ToString(), GroupExists: false,
            Flags: BaseFlags | SaleAndDirectory),
        // No groups module at all: 2420's null test refuses the group branch
        // even with a configured group and an existing record.
        new("mark-with-no-groups-module", Mark: true, PresenceGod: true,
            NoGroupsModule: true, GodGroup: GodGroup.ToString(), GroupExists: true,
            Flags: BaseFlags | SaleAndDirectory),
        // A zero configured UUID is not valid however the service answers
        // (IsNotZero, 2417 and 2422).
        new("mark-with-a-zero-configured-owner", Mark: true, PresenceGod: true,
            GodOwner: "00000000-0000-0000-0000-000000000000", AccountExists: true,
            Flags: BaseFlags | SaleAndDirectory),
        // The passing mark, through the configured owner: the reset at
        // 2432-2482, the store, the overlay to every client and the properties
        // to the god. The parcel starts with every field the reset writes set
        // to something else, so each write is visible.
        new("mark-through-the-configured-owner", Mark: true, PresenceGod: true,
            GodOwner: GodOwner.ToString(), AccountExists: true,
            GodName: "Admin Parcel", GroupOwned: true, GroupId: GodGroup.ToString(),
            OwnerId: Stranger.ToString(), Flags: EditedFlags,
            StartName: "A resident's parcel", StartSalePrice: 900,
            StartAuthBuyer: Stranger.ToString(), StartPassPrice: 12, StartPassHours: 6,
            StartDwell: 4, StartSeeAvs: false, StartOtherCleanTime: 30,
            StartObscureMusic: true, StartObscureMedia: true, HasBan: true),
        // The passing mark, through the configured group: the owner becomes the
        // group and IsGroupOwned true (2473-2474), and the group id is the
        // group (2477-2478). This is the one case that ends group-owned, so it
        // is the one that answers the overlay's membership question (1479) and
        // records the owned-by-group byte; every other case records the
        // owned-by-other byte over a parcel nobody owns.
        new("mark-through-the-configured-group", Mark: true, PresenceGod: true,
            GodGroup: GodGroup.ToString(), GroupExists: true, GodName: "Governor Land",
            GroupMember: true,
            OwnerId: ParcelOwner.ToString(), Flags: EditedFlags,
            StartName: "A resident's parcel", StartSalePrice: 700, StartDwell: 2,
            StartSeeAvs: false),
        // Both configured and both valid: the owner branch wins (2466-2475),
        // and the group id is still the group (2477-2478).
        new("mark-with-both-owner-and-group", Mark: true, PresenceGod: true,
            GodOwner: GodOwner.ToString(), AccountExists: true,
            GodGroup: GodGroup.ToString(), GroupExists: true, GodName: "Both",
            OwnerId: Stranger.ToString(), Flags: EditedFlags),
        // The parcel does not exist: 2414-2415 returns before the config gate,
        // so a god with no configured owner gets no ini alert here.
        new("mark-on-an-unknown-parcel", Mark: true, PresenceGod: true,
            Flags: BaseFlags, UnknownParcel: true),
    ];

    sealed class FixtureScene(RegionInfo info, IConfigSource config) : Scene(info)
    {
        protected override IConfigSource GetConfig() => config;

        /// <summary>The stand-in presence <c>TryGetScenePresence</c> answers with.</summary>
        public ScenePresence StandIn { get; set; }
        public UUID StandInAgent { get; set; } = UUID.Zero;

        public override bool TryGetScenePresence(UUID agentID, out ScenePresence presence)
        {
            if (StandIn is not null && agentID == StandInAgent)
            {
                presence = StandIn;
                return true;
            }
            presence = null;
            return false;
        }

        /// <summary>`Scene.AddNewAgent` 3433 puts a client in the manager.</summary>
        public void AddClient(IClientAPI client) => m_clientManager.Add(client);
    }

    sealed class SendLog
    {
        public List<object> Entries { get; } = [];

        public void Add(string client, string kind, params string[] fields)
        {
            var entry = new Dictionary<string, string> { ["client"] = client, ["kind"] = kind };
            for (int i = 0; i < fields.Length; i += 2)
                entry[fields[i]] = fields[i + 1];
            Entries.Add(entry);
        }

        public ISceneAgent Agent(string client, PresenceType type) =>
            InputProxy.For<ISceneAgent>((method, args) => method switch
            {
                "get_PresenceType" => type,
                "set_Invulnerable" => null,
                _ => throw Unexpected(method),
            });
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
        info.EstateSettings.EstateOwner = EstateOwner;
        if (c.EstateManagers)
            info.EstateSettings.AddEstateManager(Manager);

        var config = (c.Settings ?? new Settings()).Config();
        AddLandManagement(config, c);
        var scene = new FixtureScene(info, config);

        // The account service answers the actor's level for the permission
        // module and the configured owner's existence for 2417.
        scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>((m, a) =>
        {
            if (m != "GetUserAccount" || a.Length != 2)
                throw Unexpected(m);
            UUID asked = (UUID)a[1];
            if (asked == actor)
                return new UserAccount { UserLevel = c.UserLevel };
            if (asked == GodOwner && c.AccountExists)
                return new UserAccount { UserLevel = 0 };
            return null;
        }));
        if (!c.NoGroupsModule)
        {
            scene.RegisterModuleInterface<IGroupsModule>(InputProxy.For<IGroupsModule>((m, a) =>
            {
                if (m != "GetGroupRecord" || a.Length != 1)
                    throw Unexpected(m);
                return (UUID)a[0] == GodGroup && c.GroupExists
                    ? new GroupRecord { GroupID = GodGroup }
                    : null;
            }));
        }

        var permissions = new DefaultPermissionsModule();
        permissions.Initialise(config);
        permissions.AddRegion(scene);
        if (scene.RequestModuleInterface<IPermissionsModule>() != permissions)
            throw new InvalidOperationException("DefaultPermissionsModule did not register");

        var module = new LandManagementModule();
        module.Initialise(config);
        module.AddRegion(scene);
        module.RegionLoaded(scene);
        if (!ReferenceEquals(scene.LandChannel, module))
            throw new InvalidOperationException("LandManagementModule did not register as the land channel");

        var land = new LandData
        {
            GlobalID = Id("c1"),
            Name = c.StartName,
            Description = "a stored description",
            OwnerID = c.OwnerId is null ? ParcelOwner : new UUID(c.OwnerId),
            GroupID = c.GroupId is null ? UUID.Zero : new UUID(c.GroupId),
            IsGroupOwned = c.GroupOwned,
            OtherCleanTime = c.StartOtherCleanTime,
            SalePrice = c.StartSalePrice,
            PassPrice = c.StartPassPrice,
            PassHours = c.StartPassHours,
            Dwell = c.StartDwell,
            SeeAVs = c.StartSeeAvs,
            ObscureMusic = c.StartObscureMusic,
            ObscureMedia = c.StartObscureMedia,
            MediaURL = "https://example.test/stored",
            MusicURL = "https://example.test/stored-music",
            MediaType = "video/test",
            MediaDescription = "Screen",
        };
        if (c.Flags is { } flags)
            land.Flags = flags;
        if (c.StartAuthBuyer is { } buyer)
            land.AuthBuyerID = new UUID(buyer);
        if (c.HasBan)
        {
            land.ParcelAccessList.Add(new LandAccessEntry { AgentID = Stranger, Expires = 0 });
            // The enum the package ships carries no `Allow` member, so the
            // allow entry is written as the bit `AccessList.Ban` (2) and
            // `AccessList.Both` (3) are built from.
            land.ParcelAccessList.Add(new LandAccessEntry { AgentID = Observer, Flags = (AccessList)1, Expires = 0 });
        }

        var parcel = new LandObject(land, scene) { LandBitmap = Bitmap() };
        ILandObject added = module.AddLandObject(parcel);
        if (added is null)
            throw new InvalidOperationException("AddLandObject refused the parcel");
        // The constructor copies the LandData (LandObject.cs 325) and
        // AddLandObject assigns the copy's local id (755-756), so the seed the
        // handler acts on is the copy, not `land`.
        LandData seeded = added.LandData;
        int localId = c.UnknownParcel ? 99 : seeded.LocalID;
        var claimDate = seeded.ClaimDate;
        var lastDwellTimeMs = seeded.LastDwellTimeMS;
        var before = Record(seeded);

        var log = new SendLog();
        var god = Client(scene, c, actor, "god", 2001, log, PresenceType.User);
        Client(scene, c, Observer, "other", 2002, log, PresenceType.User);
        Client(scene, c, NpcAgent, "npc", 2003, log, PresenceType.Npc);

        if (c.Mark)
        {
            scene.StandInAgent = actor;
            scene.StandIn = c.NoPresence
                ? null
                : StandInPresence(c.ChildAgent, c.Npc, c.PresenceGod);
            module.ClientOnParcelGodMark(god, actor, localId);
        }
        else
        {
            module.ClientOnParcelGodForceOwner(
                localId,
                c.NewOwnerId is null ? UUID.Zero : new UUID(c.NewOwnerId),
                god);
        }

        ILandObject found = module.GetLandObject(localId);
        // `UpdateLandObject` (252-275) replaces the land object's data with a
        // copy, so a different reference is what says the handler wrote: the
        // parcel exists in the list whether or not it did.
        bool written = found is not null && !ReferenceEquals(found.LandData, seeded);
        return new
        {
            id = c.Id,
            mark = c.Mark,
            actor = c.Actor,
            localId,
            parcels = module.AllParcels().Count,
            parcelExists = found is not null,
            written,
            storedLocalId = found?.LandData.LocalID ?? -1,
            // The two writes that carry the run's own clock (2437, 2446) are
            // recorded as relations, never as values: a fixture that named the
            // second would differ on every run.
            claimDateMoved = written && found.LandData.ClaimDate != claimDate,
            // `LandData.Copy()` (761-836) carries every field except
            // `LastDwellTimeMS` (94, a public field no copy names), so
            // `UpdateLandObject` resets the dwell clock as a side effect of
            // every write either handler makes. Recorded because the port
            // carries no dwell clock to reset: `docs/found/Q706.md` has it.
            dwellTimeMoved =
                written && found.LandData.LastDwellTimeMS != lastDwellTimeMs,
            alerts = log.Entries
                .OfType<Dictionary<string, string>>()
                .Where(entry => entry["kind"] == "alert")
                .Select(entry => entry["text"])
                .ToArray(),
            sends = log.Entries.ToArray(),
            before,
            after = found is null ? null : Record(found.LandData),
        };
    }

    /// <summary>
    /// The `[LandManagement]` section <c>Initialise</c> (135-149) reads. The
    /// shipped region's section carries no administrator key
    /// (fixtures/config/region-shipped/resolved.txt 286-288), so a case that
    /// names none leaves the key out and the field keeps its zero.
    /// </summary>
    static void AddLandManagement(IConfigSource config, Case c)
    {
        if (c.NoSection)
            return;
        var section = config.AddConfig("LandManagement");
        if (c.GodOwner is not null)
            section.Set("DefaultAdministratorOwnerUUID", c.GodOwner);
        if (c.GodGroup is not null)
            section.Set("DefaultAdministratorGroupUUID", c.GodGroup);
        if (c.GodName is not null)
            section.Set("DefaultAdministratorParcelName", c.GodName);
    }

    /// <summary>
    /// A <c>ScenePresence</c> that never ran its constructor, carrying the three
    /// booleans the cases vary. 2396-2398 reads five, so the other two —
    /// <c>IsDeleted</c> and <c>IsInTransit</c> — are left at their backing
    /// fields' zero, which is what a presence that is neither deleted nor
    /// teleporting carries; no case needs either to be true.
    /// </summary>
    static ScenePresence StandInPresence(bool child, bool npc, bool god)
    {
        var presence = (ScenePresence)RuntimeHelpers.GetUninitializedObject(typeof(ScenePresence));
        SetProperty(presence, nameof(ScenePresence.IsChildAgent), child);
        SetProperty(presence, nameof(ScenePresence.IsNPC), npc);
        SetProperty(presence, nameof(ScenePresence.IsGod), god);
        return presence;
    }

    static void SetProperty(object target, string property, bool value)
    {
        PropertyInfo info = target.GetType().GetProperty(property)
            ?? throw new InvalidOperationException($"ScenePresence has no {property}");
        MethodInfo set = info.GetSetMethod(true)
            ?? throw new InvalidOperationException($"{property} has no setter");
        set.Invoke(target, [value]);
    }

    /// <summary>
    /// A recording client. `port` gives it the distinct loopback endpoint
    /// <c>ClientManager.Add</c> (ClientManager.cs 75-85) keys the second
    /// dictionary on, so all three sit in the manager at once, and `c` answers
    /// the one membership question the overlay asks.
    /// </summary>
    static IClientAPI Client(
        FixtureScene scene,
        Case c,
        UUID agent,
        string name,
        int port,
        SendLog log,
        PresenceType type)
    {
        IClientAPI client = InputProxy.For<IClientAPI>((m, a) =>
        {
            switch (m)
            {
                case "get_AgentId":
                    return agent;
                case "get_RemoteEndPoint":
                    return new IPEndPoint(IPAddress.Loopback, port);
                case "get_Scene":
                    return scene;
                case "get_SceneAgent":
                    return log.Agent(name, type);
                case "IsGroupMember":
                    // 1479 asks it over a group-owned parcel the client does
                    // not own; the case answers it as the one bit it carries.
                    return c.GroupMember;
                case "SendAlertMessage":
                    if (a.Length != 1 || a[0] is not string text)
                        throw Unexpected(m);
                    log.Add(name, "alert", "text", text);
                    return null;
                case "SendLandParcelOverlay":
                    if (a.Length != 2 || a[0] is not byte[] bytes || a[1] is not int sequence)
                        throw Unexpected(m);
                    // A digest, not the 1,024 bytes: the chunk's content is the
                    // overlay encoder's, which fixtures/parcel-overlay already
                    // pins byte for byte, and 64 chunks of hex would be half
                    // this file. The digest still tells the two parcel types
                    // apart — the owned-by-group cell differs from the
                    // owned-by-other one — and shows a regenerated fixture whose
                    // overlay moved.
                    log.Add(
                        name,
                        "overlay",
                        "sequence",
                        sequence.ToString(),
                        "length",
                        bytes.Length.ToString(),
                        "sha256",
                        Convert.ToHexString(SHA256.HashData(bytes)));
                    return null;
                case "SendLandProperties":
                    if (a.Length != 8)
                        throw Unexpected(m);
                    log.Add(
                        name,
                        "properties",
                        "sequence",
                        Convert.ToString(a[0], System.Globalization.CultureInfo.InvariantCulture),
                        "snap",
                        Equals(a[1], true) ? "true" : "false",
                        "result",
                        Convert.ToString(a[2], System.Globalization.CultureInfo.InvariantCulture),
                        "parcel",
                        (a[3] as ILandObject)?.LandData.GlobalID.ToString() ?? "",
                        "object-bonus",
                        Convert.ToString(a[4], System.Globalization.CultureInfo.InvariantCulture),
                        "parcel-prims",
                        Convert.ToString(a[5], System.Globalization.CultureInfo.InvariantCulture),
                        "sim-prims",
                        Convert.ToString(a[6], System.Globalization.CultureInfo.InvariantCulture),
                        "region-flags",
                        Convert.ToString(a[7], System.Globalization.CultureInfo.InvariantCulture));
                    return null;
                default:
                    throw Unexpected(m);
            }
        });
        scene.AddClient(client);
        return client;
    }

    /// <summary>
    /// The id each actor name sends. "god" is the stranger with the case's grid
    /// level, which <c>IsGridAdministrator</c> (640-660) reads from the account
    /// service when the scene holds no presence for them.
    /// </summary>
    static UUID ActorId(string actor) => actor switch
    {
        "god" => Stranger,
        "owner" => ParcelOwner,
        "estate-owner" => EstateOwner,
        "manager" => Manager,
        "stranger" => Stranger,
        _ => throw new InvalidOperationException($"unknown actor {actor}"),
    };

    /// <summary>
    /// <c>new LandData().Flags</c>, the field initialisers at LandData.cs
    /// 60-64. Recorded once, on every case, because it is the number the
    /// god mark's seven bits have to equal.
    /// </summary>
    static uint DefaultFlags() => new LandData().Flags;

    /// <summary>One named bit of a mask, so the fixture carries the name and
    /// the number the package gives it.</summary>
    static object Named(string name, Enum value) =>
        new { name, value = Convert.ToUInt32(value) };

    static bool[,] Bitmap()
    {
        int side = RegionSize / Constants.LandUnit;
        var bitmap = new bool[side, side];
        for (int y = 0; y < side; y++)
            for (int x = 0; x < side; x++)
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
        category = (int)(sbyte)land.Category,
        status = (int)land.Status,
        salePrice = land.SalePrice,
        claimPrice = land.ClaimPrice,
        authBuyerId = land.AuthBuyerID.ToString(),
        landingType = land.LandingType,
        userLocation = new[] { land.UserLocation.X, land.UserLocation.Y, land.UserLocation.Z },
        userLookAt = new[] { land.UserLookAt.X, land.UserLookAt.Y, land.UserLookAt.Z },
        musicUrl = land.MusicURL,
        mediaUrl = land.MediaURL,
        mediaId = land.MediaID.ToString(),
        mediaType = land.MediaType,
        mediaDescription = land.MediaDescription,
        mediaAutoScale = land.MediaAutoScale,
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
    /// What <c>LandManagementModule.RegisterCommands</c> (2698-2716) puts on the
    /// console, which <c>AddRegion</c> (181) calls. In a bare process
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
            // Both AddCommand overloads carry the module at 0 and the command
            // at 2, so one line covers either.
            ConsoleCommands.Add($"{args[0]} {args[2]}");
            return null;
        });
        MainConsole.Instance = InputProxy.For<ICommandConsole>((method, args) => method switch
        {
            "get_Commands" => commands,
            _ => throw Unexpected(method),
        });
    }

    /// <summary>
    /// The land console's own observation (Q703): what the pin's
    /// <c>HandleShowCommand</c> (2737-2768) writes for the summary leg
    /// (2744-2746 into <c>AppendParcelsSummaryReport</c> 2770-2804), the detail leg
    /// (2764 into <c>AppendParcelReport</c> 2806-2878), the unknown-local-id leg
    /// (2757-2761) and the unparseable-argument leg (2750), together with the four
    /// OpenMetaverse enum name tables the two report builders print.
    /// </summary>
    /// <remarks>
    /// The console is a real <see cref="CommandConsole"/>, so
    /// <c>RegisterCommands</c> (2698-2716) builds the pin's own help tree and
    /// <c>RunCommand</c> (769-773) splits the line with the pin's own
    /// <c>Parser</c> and hands the handler the pin's own argument array —
    /// <c>["land", "show", …]</c>, since <c>ResolveCommand</c> sets
    /// <c>result = cmd</c> and rewrites only the matched tokens. That array is what
    /// makes 2744's <c>args.Length &lt;= 2</c> the summary leg and 2750's
    /// <c>args[2]</c> the local id, so neither is assumed here.
    /// <para>
    /// The text is read from <c>System.Console.Out</c> for the length of each call,
    /// which is where <c>ConsoleBase.Output</c> (82-110) writes, so every byte is
    /// the pin's own formatting and nothing here reformats it.
    /// </para>
    /// <para>
    /// Two stand-ins feed the legs this oracle cannot reach from a region alone: an
    /// <c>IUserManagement</c> for the owner-name branch 2789-2797 and 2820-2828
    /// takes on an individually owned parcel, and an <c>IPrimCountModule</c> for
    /// the eight prim rows 2842-2850 prints — two the pin computes off the land
    /// object itself and six from an <c>IPrimCounts</c>, which the module
    /// dereferences with no null test (2844). Neither is a module
    /// this repository models, so the fixture carries every answer beside the text
    /// it produced. The port replays all of it: the seven columns and the 44 rows,
    /// the two bitmap endpoints derived from Ferroan's own parcel map, the two
    /// capacity rows from the region's own capacity and object bonus, and both
    /// stand-ins reproduced exactly, so all 44 rows are compared byte for byte
    /// against the capture and none of them is a substitution. The six counts are
    /// the ones a replay would otherwise get wrong without saying so: Ferroan's
    /// tally counts objects and a console test's region holds none, so all six
    /// would answer zero, and six zeros cannot tell six fields apart. The recorded
    /// answers are what the replay installs in their place.
    /// </para>
    /// </remarks>
    static object ObserveLandConsole()
    {
        var info = new RegionInfo
        {
            RegionName = "Fixture",
            ScopeID = Scope,
            RegionSizeX = RegionSize,
            RegionSizeY = RegionSize,
            // A known world position, so RegionHandle (427-429) is a number this
            // oracle records rather than the zero a bare RegionInfo carries, and
            // the fake IDs 1271 and 1292 build carry a region handle of their own.
            WorldLocX = 1024,
            WorldLocY = 2048,
        };
        info.EstateSettings.EstateOwner = EstateOwner;

        var config = new Settings().Config();
        AddLandManagement(config, new Case("land-console"));
        var scene = new FixtureScene(info, config);

        scene.RegisterModuleInterface<IUserManagement>(InputProxy.For<IUserManagement>((m, a) =>
        {
            if (m != "GetUserName" || a.Length != 1)
                throw Unexpected(m);
            return (UUID)a[0] == ParcelOwner ? ParcelOwnerName : AbsentResident;
        }));
        scene.RegisterModuleInterface<IPrimCountModule>(InputProxy.For<IPrimCountModule>((m, a) =>
            m == "GetPrimCounts" && a.Length == 1 ? PrimCounts() : throw Unexpected(m)));

        var permissions = new DefaultPermissionsModule();
        permissions.Initialise(config);
        permissions.AddRegion(scene);
        if (scene.RequestModuleInterface<IPermissionsModule>() != permissions)
            throw new InvalidOperationException("DefaultPermissionsModule did not register");

        // The real console, installed for the whole observation: 2700 reads
        // MainConsole.Instance.Commands, and the handlers read ConsoleScene (2739)
        // and Output (2729, 2733, 2759, 2767), all of which the real
        // CommandConsole/ConsoleBase answer. ConsoleScene is left null, the first
        // half of 2739's guard.
        var console = new CommandConsole("fixture> ");
        ICommandConsole previous = MainConsole.Instance;
        MainConsole.Instance = console;
        try
        {
            var module = new LandManagementModule();
            module.Initialise(config);
            module.AddRegion(scene);
            module.RegionLoaded(scene);
            if (!ReferenceEquals(scene.LandChannel, module))
                throw new InvalidOperationException("LandManagementModule did not register as the land channel");

            // One parcel covering the whole region. A second row would be the same
            // format string written a second time, and a whole-region parcel's last
            // cell (63, 63) is the cell a frame built the way ferroan-scene's
            // `test_parcel_cover` builds one also ends on, so both sides of the
            // comparison carry the same number.
            var parcel = AddParcel(module, scene, Id("c1"), ParcelName, ParcelOwner, UUID.Zero,
                false, ParcelStatus.LeasePending, Bitmap());
            LandData land = parcel.LandData;
            int localId = land.LocalID;
            string ownerName = OwnerNameOf(land);

            // The pin's own table, built with the seven columns 2775-2781 names and
            // the seven cells 2798-2799 put in the row. It is not a second reading
            // of the pin: the check below fails the run unless it reproduces the
            // captured text, so a column list or a width that drifted from the
            // source cannot cut a captured line at the wrong offset in the Rust
            // test that reads it.
            var probe = new ConsoleDisplayTable();
            probe.AddColumn("Parcel Name", ConsoleDisplayUtil.ParcelNameSize);
            probe.AddColumn("ID", 3);
            probe.AddColumn("Area", 6);
            probe.AddColumn("Starts", ConsoleDisplayUtil.VectorSize);
            probe.AddColumn("Ends", ConsoleDisplayUtil.VectorSize);
            probe.AddColumn("Owner", ConsoleDisplayUtil.UserNameSize);
            probe.AddColumn("fakeID", 38);
            object[] cells =
            {
                land.Name,
                land.LocalID,
                land.Area,
                parcel.StartPoint,
                parcel.EndPoint,
                ownerName,
                parcel.FakeID,
            };
            probe.AddRow(cells);
            string header = $"Land information for {info.RegionName}";
            string expected = header + "\n" + probe.ToString();
            string summaryText = Report(RunCommand(console, "land show"));
            if (summaryText != expected)
                throw new InvalidOperationException(
                    "the probe table did not reproduce the pin's summary:"
                    + Diff(expected, summaryText));

            return new
            {
                package = new
                {
                    name = typeof(ParcelFlags).Assembly.GetName().Name,
                    version = typeof(ParcelFlags).Assembly.GetName().Version?.ToString(),
                },
                // Every member of the four enums the report builders print, named
                // and numbered off the assembly the pin binds, so the port's four
                // name tables are the package's spellings and not a reading of a
                // declaration order.
                enums = new
                {
                    parcelFlags = EnumNames(typeof(ParcelFlags)),
                    landingType = EnumNames(typeof(LandingType)),
                    parcelStatus = EnumNames(typeof(ParcelStatus)),
                    parcelCategory = EnumNames(typeof(ParcelCategory)),
                },
                // What each enum's ToString() answers for a value the assembly does
                // not name, which is the leg 2833, 2834, 2836 and 2866 reach when a
                // land row carries one. The three single-valued enums answer their
                // number. The bit field does not answer the way a reading of the
                // member list suggests: bit 24 (16777216) is one the assembly leaves
                // unnamed, the gap between 8388608 and 33554432 in enums.parcelFlags,
                // and a value with that bit set answers its whole number and not the
                // names of the bits beside it. The last line is the rule's other
                // half -- the fixture parcel's own flags, every one of whose set bits
                // the assembly names, which is the value 2834 printed as the Flags
                // row of the detail text below.
                unnamed = new
                {
                    parcelStatus = ((ParcelStatus)99).ToString(),
                    landingType = ((LandingType)99).ToString(),
                    parcelCategory = ((ParcelCategory)99).ToString(),
                    parcelFlagsNone = ((ParcelFlags)0).ToString(),
                    parcelFlagsUnnamedBit = ((ParcelFlags)(1 | (1 << 24))).ToString(),
                    parcelFlagsUnnamedBitAlone = ((ParcelFlags)(1 << 24)).ToString(),
                    parcelFlagsUnnamedBetween =
                        ((ParcelFlags)((1 << 24) | (1 << 25) | 1)).ToString(),
                    // 2834 casts the row's `uint` to the enum before handing it to
                    // `AddRow`, so this is the cast value's `ToString()` and the
                    // value the detail text's Flags row carries below.
                    parcelFlagsAllNamed = ((ParcelFlags)land.Flags).ToString(),
                },
                regionName = info.RegionName,
                regionHandle = info.RegionHandle,
                standIns = new
                {
                    parcelOwner = ParcelOwner.ToString(),
                    parcelOwnerName = ownerName,
                    absentResident = AbsentResident,
                    primCounts = new
                    {
                        owner = PrimOwner,
                        @group = PrimGroup,
                        others = PrimOthers,
                        selected = PrimSelected,
                        total = PrimTotal,
                        simulator = PrimSimulator,
                    },
                },
                parcel = ParcelRecord(parcel, ownerName),
                // The four legs, each as the text the pin wrote for it.
                summary = new
                {
                    header,
                    // The seven columns 2775-2781 names, read back off the table
                    // that reproduced the capture, with the indent and the spacing
                    // `ConsoleDisplayTable.GetFormatString` (105-123) lays them out
                    // with. The port prints all seven: Starts and Ends (2778-2779)
                    // come off `ParcelMap::parcel_endpoints`, which walks the map's
                    // own cells the way `UpdateGeometryValues` (1203-1331) does.
                    columns = probe.Columns
                        .Select(column => new { name = column.Header, width = column.Width })
                        .ToArray(),
                    // The seven cells 2798-2799 put in the row, each as the
                    // `ToString()` the table's own `{i,-width}` format reaches for.
                    // A test that rebuilds the captured text from these and from
                    // `columns` is reading the pin's layout and not inventing one.
                    cells = cells.Select(cell => cell.ToString()).ToArray(),
                    indent = probe.Indent,
                    spacing = probe.TableSpacing,
                    text = summaryText,
                },
                detail = new { localId, text = Report(RunCommand(console, $"land show {localId}")) },
                missing = Report(RunCommand(console, "land show 99")),
                badText = Report(RunCommand(console, "land show not-a-number")),
            };
        }
        finally
        {
            MainConsole.Instance = previous;
        }
    }

    /// <summary>The name the user stand-in answers for an id it does not know.</summary>
    const string AbsentResident = "Absent Resident";

    /// <summary>
    /// The name the user stand-in answers for the parcel's owner, which is what
    /// 2781-2790 and 2819-2828 reach for on an individually owned parcel. The
    /// fixture records it beside the text it produced, so a reader can see the
    /// owner cell is the stand-in's answer and not the owner's id.
    /// </summary>
    const string ParcelOwnerName = "Resident One";

    /// <summary>
    /// The parcel's name, longer than the summary's forty-character first column
    /// (2776, <c>ConsoleDisplayUtil.ParcelNameSize</c>), so the capture witnesses
    /// that the pin's table overflows a column rather than clipping it.
    /// </summary>
    const string ParcelName = "A parcel name that runs past the forty character column";

    /// <summary>The six prim counts 2845-2850 reads, which are this oracle's own
    /// numbers rather than the pin's: <c>AppendParcelReport</c> dereferences
    /// <c>lo.PrimCounts</c> with no null test (2844), so the module must be there.
    /// They are distinct so a transposition shows, and the fixture carries them so
    /// a reader can see which rows they fed.</summary>
    const int PrimOwner = 11;
    const int PrimGroup = 7;
    const int PrimOthers = 5;
    const int PrimSelected = 3;
    const int PrimTotal = 26;
    const int PrimSimulator = 100;

    /// <summary>
    /// One parcel added through the module's own <c>AddLandObject</c> (739-828),
    /// which assigns the local id (755-756), fills <c>PrimCounts</c> from the
    /// prim-count module (749-750) and runs <c>ForceUpdateLandInfo</c> (819), so
    /// the geometry, the area and the fake ID at 1264-1330 are the pin's own.
    /// </summary>
    static LandObject AddParcel(
        LandManagementModule module,
        Scene scene,
        UUID globalId,
        string name,
        UUID owner,
        UUID group,
        bool groupOwned,
        ParcelStatus status,
        bool[,] bitmap)
    {
        var land = new LandData
        {
            GlobalID = globalId,
            Name = name,
            Description = $"the {name} description",
            OwnerID = owner,
            GroupID = group,
            IsGroupOwned = groupOwned,
            Status = status,
            // A bit field with names on both sides of the sale and directory pair
            // and the two URL bits the port's flag table spelled differently from
            // the assembly, so 2838's cast prints a join several names long and the
            // capture carries the spelling rather than a reading of it.
            Flags = BaseFlags
                    | (uint)(ParcelFlags.ForSale | ParcelFlags.ShowDirectory
                        | ParcelFlags.AllowTerraform | ParcelFlags.SoundLocal
                        | ParcelFlags.UrlWebPage | ParcelFlags.UrlRawHtml),
            Category = ParcelCategory.Business,
            LandingType = (byte)LandingType.LandingPoint,
            OtherCleanTime = 300,
            SalePrice = 512,
            ClaimPrice = 256,
            ClaimDate = 1_700_000_000,
            PassPrice = 96,
            PassHours = 12.5f,
            Dwell = 45,
            SeeAVs = true,
            ObscureMusic = true,
            ObscureMedia = false,
            MediaURL = "https://example.test/media",
            MusicURL = "https://example.test/music",
            MediaType = "video/test",
            MediaDescription = "Screen",
            MediaAutoScale = 1,
            MediaWidth = 1024,
            MediaHeight = 768,
            MediaLoop = true,
            UserLocation = new Vector3(128.5f, 64f, 22f),
            UserLookAt = new Vector3(130f, 66.25f, 22f),
            AuctionID = 7,
            AuthBuyerID = Stranger,
        };
        var parcel = new LandObject(land, scene) { LandBitmap = bitmap };
        ILandObject added = module.AddLandObject(parcel);
        if (added is null)
            throw new InvalidOperationException($"AddLandObject refused the parcel {name}");
        return (LandObject)added;
    }

    /// <summary>The stand-in prim counts 2846 dereferences.</summary>
    static IPrimCounts PrimCounts() => InputProxy.For<IPrimCounts>((method, args) => method switch
    {
        "get_Owner" => PrimOwner,
        "get_Group" => PrimGroup,
        "get_Others" => PrimOthers,
        "get_Selected" => PrimSelected,
        "get_Total" => PrimTotal,
        "get_Simulator" => PrimSimulator,
        _ => throw Unexpected(method),
    });

    /// <summary>
    /// The owner name both report builders reach for the fixture's parcel: the
    /// user stand-in's answer, because the parcel is individually owned, which is
    /// the 2794-2797 and 2825-2828 leg of each ternary. The group leg (2789-2793
    /// and 2820-2824) is read and not measured — one parcel cannot be group owned
    /// and individually owned at once, and this fixture holds one — so
    /// docs/found/Q703.md records it as a reading.
    /// </summary>
    static string OwnerNameOf(LandData land)
    {
        if (land.IsGroupOwned)
            throw new InvalidOperationException(
                "the land console fixture holds one individually owned parcel");
        return ParcelOwnerName;
    }

    /// <summary>
    /// One parcel's inputs beside the name its owner cell carries. The two AABB
    /// corners and the claim date are recorded here and not in <see cref="Record"/>,
    /// which the twenty-four god-packet cases share and which carries neither:
    /// 2817-2818 and 2868 print them, so the fixture has to hold what the pin
    /// printed and what a test reading it has to rebuild the parcel from.
    /// </summary>
    static object ParcelRecord(LandObject lo, string ownerName)
    {
        var land = lo.LandData;
        return new
        {
            record = Record(land),
            fakeId = land.FakeID.ToString(),
            claimDate = land.ClaimDate,
            startPoint = new[] { lo.StartPoint.X, lo.StartPoint.Y },
            endPoint = new[] { lo.EndPoint.X, lo.EndPoint.Y },
            aabbMin = new[] { land.AABBMin.X, land.AABBMin.Y, land.AABBMin.Z },
            aabbMax = new[] { land.AABBMax.X, land.AABBMax.Y, land.AABBMax.Z },
            ownerName,
        };
    }

    /// <summary>
    /// Run one console line and return what the pin wrote. <c>ConsoleBase.Output</c>
    /// (82-108) writes to <c>System.Console.Out</c>, so the capture is that writer
    /// for the length of the call; the process's own result line is printed after
    /// every capture is released.
    /// </summary>
    static string RunCommand(CommandConsole console, string line)
    {
        var captured = new StringWriter();
        TextWriter saved = System.Console.Out;
        System.Console.SetOut(captured);
        try
        {
            console.RunCommand(line);
        }
        finally
        {
            System.Console.SetOut(saved);
        }
        return captured.ToString();
    }

    /// <summary>
    /// The captured text as the report it holds. <c>ConsoleBase.Output</c> ends
    /// every call with a newline of its own (82-108) and the report already ends
    /// with one — the table's format string does (117-121), and 2771's
    /// <c>"Land information for {0}\n"</c> does for the summary's first line — so
    /// the capture ends with two and the second is the console's, not the report's.
    /// Only that one is dropped: the report's own final newline stays, because a
    /// test that compares the whole text has to compare it whole.
    /// </summary>
    static string Report(string captured) =>
        captured.EndsWith('\n') ? captured[..^1] : captured;

    /// <summary>
    /// Where two texts of this oracle's own first differ, for the probe check's
    /// failure: the first line that is not equal, or the length of the shorter one
    /// when one is a prefix of the other.
    /// </summary>
    static string Diff(string expected, string actual)
    {
        string[] want = expected.Split('\n');
        string[] got = actual.Split('\n');
        for (int i = 0; i < Math.Min(want.Length, got.Length); i++)
        {
            if (want[i] != got[i])
                return $"line {i + 1} of {want.Length} is [{want[i]}] and not [{got[i]}]";
        }
        return $"one text has {want.Length} lines and the other {got.Length}";
    }

    /// <summary>
    /// One enum's every member, named, with the number the package gives it. The two
    /// report builders print <c>ld.Status</c> (2836), <c>(ParcelFlags)ld.Flags</c>
    /// (2838), <c>(LandingType)ld.LandingType</c> (2840) and <c>ld.Category</c>
    /// (2869) through their own <c>ToString()</c>, so the spellings are read off the
    /// assembly the pin binds and not inferred from a declaration order.
    /// </summary>
    static object[] EnumNames(Type type)
    {
        Type underlying = Enum.GetUnderlyingType(type);
        string[] names = Enum.GetNames(type);
        Array values = Enum.GetValues(type);
        var rows = new List<object>();
        for (int i = 0; i < names.Length; i++)
        {
            rows.Add(new
            {
                name = names[i],
                value = Convert.ChangeType(
                    values.GetValue(i), underlying, System.Globalization.CultureInfo.InvariantCulture),
            });
        }
        return rows.ToArray();
    }

    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: GodLandOracle generate|verify <directory> --revision <40 hex>");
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
                    stranger = Stranger.ToString(),
                    forcedOwner = ForcedOwner.ToString(),
                    godOwner = GodOwner.ToString(),
                    godGroup = GodGroup.ToString(),
                    observer = Observer.ToString(),
                    npcAgent = NpcAgent.ToString(),
                },
                // The two masks and the four enum values the handlers write,
                // named bit by bit and read off the package the pin binds, so
                // the port's constants are the pin's numbers and not a reading
                // of them. Every case carries the same six, so they sit here
                // once rather than in each record.
                numbers = new
                {
                    saleAndDirectory = new[]
                    {
                        Named("ForSale", ParcelFlags.ForSale),
                        Named("ForSaleObjects", ParcelFlags.ForSaleObjects),
                        Named("SellParcelObjects", ParcelFlags.SellParcelObjects),
                        Named("ShowDirectory", ParcelFlags.ShowDirectory),
                    },
                    godMark = new[]
                    {
                        Named("AllowFly", ParcelFlags.AllowFly),
                        Named("AllowLandmark", ParcelFlags.AllowLandmark),
                        Named("AllowAPrimitiveEntry", ParcelFlags.AllowAPrimitiveEntry),
                        Named("AllowDeedToGroup", ParcelFlags.AllowDeedToGroup),
                        Named("CreateObjects", ParcelFlags.CreateObjects),
                        Named("AllowOtherScripts", ParcelFlags.AllowOtherScripts),
                        Named("AllowVoiceChat", ParcelFlags.AllowVoiceChat),
                    },
                    saleAndDirectoryMask = SaleAndDirectory,
                    godMarkMask = GodMarkFlags,
                    // `LandData`'s own default flags (LandData.cs 60-64), which
                    // turn out to be the same seven bits the mark writes.
                    landDataDefaultFlags = DefaultFlags(),
                    // The four enum values the reset writes (2436, 2440-2444,
                    // 2445, 2464).
                    landingTypeDirect = (int)(byte)LandingType.Direct,
                    parcelCategoryNone = (int)(sbyte)ParcelCategory.None,
                    parcelStatusLeased = (int)ParcelStatus.Leased,
                },
                // What the real AddRegion path registered: proof the run reached
                // RegisterCommands (181, 2700) rather than faulting there. Each
                // case registers the same five, so the list is deduplicated.
                console = new { commands = ConsoleCommands.Distinct().ToArray() },
                // The land console's own observation (Q703): `land show`'s four
                // legs as the pin wrote them, the four enum name tables the two
                // report builders print, and the one parcel behind them.
                landConsole = ObserveLandConsole(),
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
            Console.Error.WriteLine($"god-land: {error}");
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
                Console.Error.WriteLine($"god-land: missing fixture {path}");
                return 1;
            }
            string storedText = File.ReadAllText(path).ReplaceLineEndings("\n");
            if (storedText != json)
            {
                Console.Error.WriteLine("god-land: fixture differs from the pinned observation");
                return 1;
            }
        }
        Console.WriteLine($"god-land: {count} cases {args[0]} passed");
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
