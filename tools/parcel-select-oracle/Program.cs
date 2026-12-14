// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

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

namespace Ferroan.ParcelSelectOracle;

/// <summary>
/// Observations of the pinned parcel selection:
/// <c>LandManagementModule.ClientOnParcelSelectObjects</c>
/// (LandManagementModule.cs 1705-1708 at Pin10 7dbaf74dd6) into
/// <c>LandObject.SendForceObjectSelect</c> (LandObject.cs 1743-1780), the
/// decision the UDP <c>ParcelSelectObjects</c> handler reaches through
/// <c>LLClientView.HandleParcelSelectObjects</c> (10935-10949).
/// </summary>
/// <remarks>
/// The scene is a real <c>Scene</c> over a real <c>RegionInfo</c>, the
/// permission decision is the real <c>DefaultPermissionsModule</c> (registered
/// as PermissionsModule.cs 273 does), the parcel is a real <c>LandObject</c>
/// and the prims are real <c>SceneObjectGroup</c>s added through
/// <c>AddPrimOverMe</c> — the list <c>SendForceObjectSelect</c> walks. The
/// dispatch is the real <c>ClientOnParcelSelectObjects</c> over its real
/// <c>m_landList</c>, so a missing local id throws there exactly as the pin
/// throws (TB234). The land channel is a recording stand-in that captures the
/// <c>List&lt;uint&gt;</c> handed to <c>SendForceClientSelectObjects</c>
/// (LLClientView.cs 6920). Nothing here reimplements the decision.
/// The fixture also records the header of the packet
/// <c>SendForceClientSelectObjects</c> writes, under <c>header</c>: the
/// reliable bit the pinned assembly constructs and the pin's three lines never
/// clear, the packet's id and frequency, the <c>MSG_*</c> constants
/// <c>LLUDPServer.SendPacketData</c> tests, and the flag byte and length of
/// each of the three chunk shapes its loop writes.
/// </remarks>
static class Program
{
    static UUID Id(string tail) => new("00000000-0000-4000-8000-" + tail.PadLeft(12, '0'));

    static readonly UUID Scope = Id("5c0be");
    static readonly UUID EstateOwner = Id("e1");
    static readonly UUID Manager = Id("e2");
    static readonly UUID ParcelOwner = Id("a1");
    static readonly UUID Stranger = Id("b1");
    static readonly UUID ParcelGroup = Id("f1");
    static readonly UUID OtherGroup = Id("f2");

    const int RegionSize = 256;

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

    /// <summary>One prim over the parcel: the local id and owner/group the pin reads.</summary>
    record PrimSpec(uint LocalId, string Owner = null, string Group = null);

    /// <summary>
    /// One selection request. The parcel's owner, group and group-owned flag,
    /// the prims over it, the requester and the request type
    /// (<c>LandChannel.LAND_SELECT_OBJECTS_*</c> 2/4/8 and
    /// <c>ObjectReturnType.List</c> 16), and whether the local id is missing.
    /// </summary>
    record Case(
        string Id,
        string Actor = "stranger",
        int UserLevel = 0,
        bool Member = false,
        ulong Powers = 0,
        bool EstateManagers = false,
        string OwnerId = null,
        string GroupId = null,
        bool GroupOwned = false,
        int ParcelLocalId = 1,
        PrimSpec[] Prims = null,
        uint RequestType = 2,
        string[] ReturnIds = null,
        bool MissingParcel = false);

    sealed class FixtureScene(RegionInfo info, IConfigSource config) : Scene(info)
    {
        protected override IConfigSource GetConfig() => config;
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
            // A member of the parcel's group carries the asked powers, which is
            // what `IsGroupMember` (PermissionsModule.cs 530-544) tests.
            return c.Member
                ? new GroupMembershipData { GroupPowers = c.Powers }
                : null;
        }));

        var module = new DefaultPermissionsModule();
        module.Initialise(config);
        module.AddRegion(scene);
        if (scene.RequestModuleInterface<IPermissionsModule>() is null)
            throw new InvalidOperationException("DefaultPermissionsModule did not register");

        var land = new LandData
        {
            GlobalID = Id("c1"),
            LocalID = c.ParcelLocalId,
            Name = "Your Parcel",
            Description = "",
            OwnerID = c.OwnerId is null ? ParcelOwner : new UUID(c.OwnerId),
            GroupID = c.GroupId is null ? UUID.Zero : new UUID(c.GroupId),
            IsGroupOwned = c.GroupOwned,
        };
        var parcel = new LandObject(land, scene) { LandBitmap = Bitmap() };
        foreach (PrimSpec p in c.Prims ?? Array.Empty<PrimSpec>())
        {
            var group = new SceneObjectGroup(Ref(p.Owner), Vector3.Zero, PrimitiveBaseShape.CreateBox())
            {
                GroupID = Ref(p.Group),
                LocalId = p.LocalId,
            };
            parcel.AddPrimOverMe(group);
        }

        // The recording land channel: the ids `SendForceObjectSelect` hands to
        // `SendForceClientSelectObjects` (LLClientView.cs 6920). A refused
        // caller never reaches it; an admitted caller with no match reaches it
        // with an empty list, and the pin's send loop then writes nothing.
        List<uint> sent = null;
        var client = InputProxy.For<IClientAPI>((m, a) =>
        {
            if (m == "get_AgentId")
                return actor;
            if (m == "SendForceClientSelectObjects")
            {
                sent = ((List<uint>)a[0]).ToList();
                return null;
            }
            throw Unexpected(m);
        });

        // The real dispatch over the real land list. A missing local id throws
        // at `m_landList[local_id]` (1707) before any selection (TB234).
        var land2 = new LandManagementModule();
        var field = typeof(LandManagementModule).GetField(
            "m_landList", BindingFlags.Instance | BindingFlags.NonPublic);
        var landList = (Dictionary<int, ILandObject>)field.GetValue(land2);
        int requestLocalId = c.MissingParcel ? 9999 : c.ParcelLocalId;
        if (!c.MissingParcel)
            landList[c.ParcelLocalId] = parcel;
        var returnIds = (c.ReturnIds ?? Array.Empty<string>()).Select(Ref).ToList();

        string thrown = null;
        try
        {
            land2.ClientOnParcelSelectObjects(requestLocalId, (int)c.RequestType, returnIds, client);
        }
        catch (Exception error)
        {
            thrown = error.GetType().Name;
        }

        return new
        {
            id = c.Id,
            actor = c.Actor,
            requestType = (int)c.RequestType,
            thrown,
            called = sent is not null,
            ids = sent is null
                ? Array.Empty<uint>()
                : sent.OrderBy(value => (long)value).ToArray(),
        };
    }

    /// <summary>
    /// One chunk of the packet <c>SendForceClientSelectObjects</c> writes, built
    /// the way its loop builds it — <c>_Header.ResetList</c> (6932, 6937),
    /// <c>Data</c> (6958) and <c>Header.Zerocoded</c> (6959) — and measured on
    /// the pinned assembly for the flags and the length
    /// <c>LLUDPServer.SendPacketData</c> puts on the wire.
    /// </summary>
    sealed class ChunkFacts
    {
        public string Name { get; set; }
        public bool ResetList { get; set; }
        public int Count { get; set; }
        public bool Reliable { get; set; }
        public bool Zerocoded { get; set; }
        public bool Resent { get; set; }
        public bool AppendedAcks { get; set; }
        public int Flags { get; set; }
        public int Length { get; set; }
    }

    /// <summary>
    /// The header of the <c>ForceObjectSelect</c> packet, measured on the
    /// assembly the pin ships (UtopiaSkye.OpenMetaverse 1.2.9, libopenmetaverse
    /// a3596616) rather than read off the call site.
    /// <c>SendForceClientSelectObjects</c> sets only <c>ResetList</c>,
    /// <c>Data</c> and <c>Zerocoded</c> and never touches
    /// <c>Header.Reliable</c>, so the reliable bit on the wire is the one
    /// <c>Packet.BuildPacket</c> constructs. That bit is what decides the
    /// packet's fate: <c>LLUDPServer.SendPacketData</c> tests
    /// <c>MSG_RELIABLE</c> out of the flag byte and installs
    /// <c>ResendUnacked</c> when it is set (LLUDPServer.cs 820-821). The
    /// packet is never recycled — <c>PacketPool.ReturnPacket</c> pools only
    /// four types and <c>ForceObjectSelect</c> is not one of them, so every
    /// <c>GetPacket</c> cold-builds and no stale header can arrive (195-231).
    /// </summary>
    sealed class HeaderFacts
    {
        public bool ReliableAsBuilt { get; set; }
        public bool ZerocodedAsBuilt { get; set; }
        public int Id { get; set; }
        public string Frequency { get; set; }
        public int MsgReliable { get; set; }
        public int MsgZerocoded { get; set; }
        public int MsgResent { get; set; }
        public int MsgAppendedAcks { get; set; }
        public List<ChunkFacts> Chunks { get; set; } = new();
    }

    /// <summary>
    /// The packet the pin's pool hands out, cold-built through
    /// <c>Packet.BuildPacket</c> exactly as <c>PacketPool.GetPacket</c> does for
    /// a type it does not recycle.
    /// </summary>
    static OpenMetaverse.Packets.ForceObjectSelectPacket BuildSelect() =>
        (OpenMetaverse.Packets.ForceObjectSelectPacket)
            OpenMetaverse.Packets.Packet.BuildPacket(
                OpenMetaverse.Packets.PacketType.ForceObjectSelect);

    /// <summary>
    /// One chunk, written the way the pin writes it, then serialized: the flag
    /// byte and the length <c>SendPacketData</c> would send.
    /// </summary>
    static ChunkFacts Chunk(string name, bool resetList, uint[] localIds)
    {
        var pack = BuildSelect();
        pack._Header.ResetList = resetList;
        var data = new OpenMetaverse.Packets.ForceObjectSelectPacket.DataBlock[localIds.Length];
        for (int i = 0; i < localIds.Length; i++)
        {
            data[i] = new OpenMetaverse.Packets.ForceObjectSelectPacket.DataBlock
            {
                LocalID = localIds[i],
            };
        }
        pack.Data = data;
        pack.Header.Zerocoded = true;
        byte[] bytes = pack.ToBytes();
        return new ChunkFacts
        {
            Name = name,
            ResetList = resetList,
            Count = localIds.Length,
            Reliable = pack.Header.Reliable,
            Zerocoded = pack.Header.Zerocoded,
            Resent = pack.Header.Resent,
            AppendedAcks = pack.Header.AppendedAcks,
            Flags = bytes[0],
            Length = bytes.Length,
        };
    }

    /// <summary>
    /// The header facts of the packet a forced selection sends. The three chunks
    /// are the shapes the pin's loop writes: the first chunk (which resets the
    /// viewer's list), a rest chunk, and a full 251-id chunk at
    /// <c>MAX_OBJECTS_PER_PACKET</c> (6925). The reliable bit is the same on all
    /// three, because the pin's three lines never touch it.
    /// </summary>
    static HeaderFacts ObserveHeader()
    {
        var built = BuildSelect();
        var facts = new HeaderFacts
        {
            ReliableAsBuilt = built.Header.Reliable,
            ZerocodedAsBuilt = built.Header.Zerocoded,
            Id = built.Header.ID,
            Frequency = built.Header.Frequency.ToString(),
            MsgReliable = Helpers.MSG_RELIABLE,
            MsgZerocoded = Helpers.MSG_ZEROCODED,
            MsgResent = Helpers.MSG_RESENT,
            MsgAppendedAcks = Helpers.MSG_APPENDED_ACKS,
        };
        var full = new uint[251];
        for (int i = 0; i < full.Length; i++)
        {
            full[i] = (uint)i;
        }
        facts.Chunks.Add(Chunk("first", true, [100, 101, 250]));
        facts.Chunks.Add(Chunk("rest", false, [250]));
        facts.Chunks.Add(Chunk("full", true, full));
        return facts;
    }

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
    /// The id a prim owner, a prim group or a returned owner name stands for.
    /// Null is the zero id, which is what a nil group and a prim with no group
    /// carry.
    /// </summary>
    static UUID Ref(string name) => name switch
    {
        null => UUID.Zero,
        "owner" => ParcelOwner,
        "estate-owner" => EstateOwner,
        "manager" => Manager,
        "stranger" => Stranger,
        "parcelGroup" => ParcelGroup,
        "otherGroup" => OtherGroup,
        _ => throw new InvalidOperationException($"unknown reference {name}"),
    };

    static bool[,] Bitmap()
    {
        int side = RegionSize / Constants.LandUnit;
        var bitmap = new bool[side, side];
        for (int y = 0; y < side; y++)
            for (int x = 0; x < side; x++)
                bitmap[x, y] = true;
        return bitmap;
    }

    static Exception Unexpected(string method) =>
        new InvalidOperationException($"unexpected service call {method}");

    // `LandChannel.LAND_SELECT_OBJECTS_OWNER/GROUP/OTHER` (LandChannel.cs
    // 49-51) and `ObjectReturnType.List` (OpenMetaverse ParcelManager.cs 44-58).
    const uint OWNER = 2;
    const uint GROUP = 4;
    const uint OTHER = 8;
    const uint LIST = 16;
    const ulong LAND_OPTIONS = (ulong)GroupPowers.LandOptions;

    static readonly Case[] Cases =
    [
        // The owner's own prims only: a wrong filter that took every prim over
        // the parcel would also answer 11.
        new("owner-select", Actor: "owner", RequestType: OWNER,
            Prims: [new PrimSpec(10, Owner: "owner"), new PrimSpec(11, Owner: "stranger")]),
        // A stranger is refused the LandOptions gate, so no packet and no call.
        new("owner-select-refused", Actor: "stranger", RequestType: OWNER,
            Prims: [new PrimSpec(10, Owner: "owner")]),
        // The group's prims when the parcel group is non-zero: 20 matches,
        // 21 (nil group) and 22 (another group) do not.
        new("group-select", Actor: "member", Member: true, Powers: LAND_OPTIONS,
            GroupOwned: true, GroupId: ParcelGroup.ToString(), RequestType: GROUP,
            Prims: [
                new PrimSpec(20, Owner: "stranger", Group: "parcelGroup"),
                new PrimSpec(21, Owner: "stranger"),
                new PrimSpec(22, Owner: "stranger", Group: "otherGroup"),
            ]),
        // The parcel group is zero, so the group rule admits nothing even though
        // the caller is admitted: called, with an empty list.
        new("group-select-parcel-group-zero", Actor: "owner", RequestType: GROUP,
            Prims: [new PrimSpec(20, Owner: "owner", Group: "parcelGroup")]),
        // Other: every prim not owned by the requester (the parcel owner).
        new("other-select", Actor: "owner", RequestType: OTHER,
            Prims: [
                new PrimSpec(30, Owner: "owner"),
                new PrimSpec(31, Owner: "stranger"),
                new PrimSpec(32, Owner: "manager"),
            ]),
        // List: the prims whose owner is in the returned list.
        new("list-select", Actor: "owner", RequestType: LIST, ReturnIds: ["stranger"],
            Prims: [
                new PrimSpec(40, Owner: "stranger"),
                new PrimSpec(41, Owner: "manager"),
                new PrimSpec(42, Owner: "owner"),
            ]),
        // A prim with local id 0 is never forced (`obj.LocalId > 0`, 1755).
        new("zero-local-id-excluded", Actor: "owner", RequestType: OWNER,
            Prims: [new PrimSpec(0, Owner: "owner"), new PrimSpec(50, Owner: "owner")]),
        // TB233: the estate manager is refused the LandOptions gate even though
        // the call site passes allowManager true.
        new("estate-manager-refused", Actor: "manager", EstateManagers: true, RequestType: OWNER,
            Prims: [new PrimSpec(10, Owner: "owner")]),
        // An administrator is admitted.
        new("admin-admits", Actor: "admin", UserLevel: 200, RequestType: OWNER,
            Prims: [new PrimSpec(60, Owner: "owner")]),
        // A group member with the power is admitted on a group-owned parcel and
        // the owner rule then selects the parcel owner's prims.
        new("member-admits-owner-select", Actor: "member", Member: true, Powers: LAND_OPTIONS,
            GroupOwned: true, GroupId: ParcelGroup.ToString(), OwnerId: ParcelGroup.ToString(),
            RequestType: OWNER,
            Prims: [new PrimSpec(70, Owner: "parcelGroup")]),
        // A member without the LandOptions power is refused.
        new("member-without-power-refused", Actor: "member", Member: true,
            Powers: (ulong)GroupPowers.ChangeMedia,
            GroupOwned: true, GroupId: ParcelGroup.ToString(), RequestType: OWNER,
            Prims: [new PrimSpec(10, Owner: "owner")]),
        // TB234: an unknown local id throws at the dispatch before any selection.
        new("missing-parcel-throws", Actor: "owner", RequestType: OWNER, MissingParcel: true),
        // An admitted caller with no match is called with an empty list, and the
        // pin's send loop writes nothing.
        new("admitted-empty", Actor: "owner", RequestType: LIST, ReturnIds: ["stranger"],
            Prims: [new PrimSpec(40, Owner: "owner")]),
    ];

    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: ParcelSelectOracle generate|verify <directory> --revision <40 hex>");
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
                    parcelGroup = ParcelGroup.ToString(),
                    otherGroup = OtherGroup.ToString(),
                },
                header = ObserveHeader(),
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
            Console.Error.WriteLine($"parcel-select: {error}");
            return 1;
        }

        string digest = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(json)))
            .ToLowerInvariant();
        string digestPath = Path.Combine(Path.GetDirectoryName(path)!, "digest.txt");
        string revisionPath = Path.Combine(Path.GetDirectoryName(path)!, "revision.txt");

        if (args[0] == "generate")
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            File.WriteAllText(path, json);
            File.WriteAllText(digestPath, digest + "\n");
            File.WriteAllText(revisionPath, args[3] + "\n");
            Console.WriteLine($"parcel-select: {count} cases, digest {digest}");
            return 0;
        }

        if (!File.Exists(path) || !File.Exists(digestPath))
        {
            Console.Error.WriteLine($"parcel-select: missing fixture {path}");
            return 1;
        }
        string storedText = File.ReadAllText(path).ReplaceLineEndings("\n");
        string storedDigest = File.ReadAllText(digestPath).Trim();
        if (storedText != json || storedDigest != digest)
        {
            Console.Error.WriteLine("parcel-select: fixture does not match this revision");
            return 1;
        }
        string storedRevision = File.Exists(revisionPath)
            ? File.ReadAllText(revisionPath).Trim()
            : "";
        if (storedRevision != args[3])
        {
            Console.Error.WriteLine("parcel-select: revision.txt does not match");
            return 1;
        }
        Console.WriteLine($"parcel-select: {count} cases match");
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