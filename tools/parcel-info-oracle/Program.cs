// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Net;
using System.Net.Sockets;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text.Json;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Framework.Console;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;
using TokenBucket = OpenSim.Region.ClientStack.LindenUDP.TokenBucket;

namespace Ferroan.ParcelInfoOracle;

/// <summary>
/// Observations of the pinned <c>LandManagementModule.ClientOnParcelInfoRequest</c>
/// (LandManagementModule.cs 2296-2373 at Pin10 7dbaf74dd6) and
/// <c>LLClientView.SendParcelInfo</c> (LLClientView.cs 3836-3868): the
/// <c>ParcelInfoReply</c> the region puts on the wire for a viewer's
/// <c>ParcelInfoRequest</c>, the 30 s <c>ExpiringCacheOS</c> entries behind it
/// (99, 2301, 2339), and the reply's maturity byte with its three sources kept
/// distinct — the region maturity round trip through the two conversions, the
/// <c>ForSale</c> <c>1 &lt;&lt; 7</c> bit and the group-owned <c>0x04</c> bit.
/// </summary>
/// <remarks>
/// Every case runs the real module over a real <c>Scene</c>: <c>Initialise</c>,
/// <c>AddRegion</c> and <c>RegionLoaded</c> as the region calls them, a real
/// <c>DefaultDwellModule</c> behind the case's config, the parcel added through
/// the public <c>AddLandObject</c> so the geometry pass writes the fake id, and
/// the handler invoked by reflection exactly where the client's
/// <c>OnParcelInfoRequest</c> event lands it (10828-10836). The reply is
/// captured off a loopback socket from the pin's own UDP stack — an
/// uninitialized <c>LLClientView</c> with the real <c>LLUDPServer</c> and
/// <c>LLUDPClient</c> the region would have built. Nothing here reimplements a
/// decision the pin makes.
/// </remarks>
static class Program
{
    const int RegionSize = 256;

    static UUID Id(string tail) => new("00000000-0000-4000-8000-" + tail.PadLeft(12, '0'));

    static readonly UUID Scope = Id("5c0be");
    static readonly UUID ParcelOwner = Id("a1");
    static readonly UUID AgentId = Id("701");

    /// <summary>A foreign region handle: valid to parse, never this region's.</summary>
    static readonly ulong ForeignHandle = (2048UL << 32) | 4096UL;

    /// <summary>
    /// One harness action. <c>request</c> sends an id through the handler;
    /// <c>rename</c> edits the stored parcel through the module's
    /// <c>UpdateLandObject</c>; <c>simname</c> and <c>maturity</c> change the
    /// live region; <c>rewind</c> moves the cache's clock and <c>purge</c>
    /// runs its sweep.
    /// </summary>
    sealed record Step(string Kind, string Arg = null);

    sealed record Case
    {
        public required string Id { get; init; }
        public string Cells { get; init; } = "all";
        public bool ForSale { get; init; }
        public bool GroupOwned { get; init; }
        public string OwnerId { get; init; }
        public float? Dwell { get; init; }
        public int? SalePrice { get; init; }
        public uint? AuctionId { get; init; }
        public string Name { get; init; } = "First Name";
        public string Desc { get; init; } = "";
        public float[] UserLocation { get; init; }
        public float[] AabbMin { get; init; }
        public float[] AabbMax { get; init; }
        public int? Area { get; init; }
        public string SnapshotId { get; init; }
        public int Maturity { get; init; }
        public string RegionName { get; init; } = "Fixture Region";
        public uint WorldLocX { get; init; } = 1024;
        public uint WorldLocY { get; init; } = 2048;
        public bool DwellModule { get; init; } = true;
        public bool LandService { get; init; }
        public Step[] Steps { get; init; } = [new("request", "own")];
    }

    static readonly Case[] Cases =
    [
        // The parcel's own fake id: GetLandObjectByfakeID's exact-map hit
        // (937-947) before its clipped fallback (949-951), and the reply echoes
        // the requested id, not the one in landData (2357).
        new()
        {
            Id = "own-fakeid",
            Name = "Sunset Home",
            Desc = "A quiet parcel",
            SalePrice = 1500,
            AuctionId = 9,
            SnapshotId = Id("51").ToString(),
            Dwell = 2.5f,
            UserLocation = [130f, 130f, 25f],
        },
        // A synthetic point inside the parcel: the map misses, the clipped
        // lookup (985-1017) resolves, and the reply still echoes the requested
        // id, so the landmark the viewer asked for comes back.
        new() { Id = "synthetic-inside", Name = "Sunset Home", Steps = [new("request", "point:100,100")] },
        // The gap cell: the clipped lookup indexes m_landList[0] on an unmarked
        // cell and the KeyNotFoundException escapes its catch (only
        // IndexOutOfRangeException is caught, 1009-1016), so the Add at 2339
        // never runs: nothing is cached and nothing is sent.
        new() { Id = "gap-cell", Cells = "west", Steps = [new("request", "point:200,100")] },
        // The zero id returns at 2298-2299 before the cache is touched. The id
        // itself still parses (handle 0, x 0, y 0): the zero check is the
        // handler's, not the parse's.
        new() { Id = "zero-id", Steps = [new("request", "zero")] },
        // The unparseable id caches the null: byte 9 at 64 fails the position
        // check (Util.cs 2517), the loop breaks with data null and the Add
        // stores the null. The second request hits the cached null and sends
        // nothing, and the hit still refreshes the entry's expiry.
        new() { Id = "unparseable-id", Steps = [new("request", "bad64"), new("request", "bad64")] },
        // The pin's validation, one refused byte at a time. `unparseable-id`
        // fails the byte-9 position check; these five fail the byte-0, byte-4,
        // byte-13, byte-14 and byte-15 conditions (Util.cs 2509-2519), each
        // with every other validation byte passing, so the recording attributes
        // each rejection to its own byte and records `ok: false` with the out
        // values the pin's parser read before the refusal. The parse agreement
        // test reads all six conditions against those recorded answers: a port
        // that dropped any one of them parses its case where the pin refused.
        new() { Id = "bad-byte-0", Steps = [new("request", "bad-byte:0")] },
        new() { Id = "bad-byte-4", Steps = [new("request", "bad-byte:4")] },
        new() { Id = "bad-byte-13", Steps = [new("request", "bad-byte:13")] },
        new() { Id = "bad-byte-14", Steps = [new("request", "bad-byte:14")] },
        new() { Id = "bad-byte-15", Steps = [new("request", "bad-byte:15")] },
        // The maturity chain. The stored region maturity goes through
        // ConvertMaturityToAccessLevel into the captured region access (2323),
        // back through ConvertAccessLevelToMaturity into the HACK RegionInfo's
        // settings (2368), and through both again into the reply's base byte
        // (3850): 0, 1 and 2 keep their value; 3 and -1 land on 0 through the
        // uint cast. These five cases keep that byte's region-maturity source
        // distinct from the two bits below.
        new() { Id = "maturity-0", Maturity = 0 },
        new() { Id = "maturity-1", Maturity = 1 },
        new() { Id = "maturity-2", Maturity = 2 },
        new() { Id = "maturity-3", Maturity = 3 },
        new() { Id = "maturity-negative", Maturity = -1 },
        // The two bits after the chain: ForSale sets 1 << 7 (3852-3853) and the
        // group-owned flag sets 0x04 (3855-3856), each OR-ed onto the chain's
        // byte and never folded into it.
        new() { Id = "forsale-bit", Maturity = 1, ForSale = true },
        new() { Id = "group-owned-bit", Maturity = 2, GroupOwned = true },
        new() { Id = "forsale-group-bits", Maturity = 2, GroupOwned = true, ForSale = true },
        // The region access is captured at the miss (2323) and frozen in the
        // cached entry: a maturity change after the miss does not reach a
        // cache hit, which keeps building its HACK RegionInfo from the cached
        // access (2368).
        new()
        {
            Id = "maturity-frozen-at-miss",
            Maturity = 0,
            Steps = [new("request", "own"), new("maturity", "2"), new("request", "own")],
        },
        // The dwell truncation (2348-2350): the module's GetDwell casts to int
        // in place on the cached LandData — the same object the store holds —
        // so the first reply carries 12.0, the store reads 12.0, and the second
        // request serves the truncated value from the cache.
        new()
        {
            Id = "dwell-truncate",
            Dwell = 12.7f,
            Steps = [new("request", "own"), new("request", "own")],
        },
        // Without the dwell module the truncation is skipped (2349) and the
        // stored fraction goes out untouched.
        new() { Id = "dwell-module-absent", DwellModule = false, Dwell = 12.7f },
        // The cache serves the miss-time LandData: UpdateLandObject (252-275)
        // replaces the stored object, so the cached entry keeps the old name
        // while the region name is read live at send time (2364) — the two
        // staleness rules the 30 s window has.
        new()
        {
            Id = "cache-hit-stale",
            Name = "First Name",
            Steps =
            [
                new("request", "own"),
                new("rename", "Second Name"),
                new("simname", "Renamed"),
                new("request", "own"),
            ],
        },
        // The refresh rule (ExpiringCacheOS.TryGetValue 296-323): a hit past
        // the expiry still answers and moves the expiry to now + 30000 without
        // testing the old one. The purge (101-144) then removes what is past
        // due, strictly (expire > 0 && expire < now), and the next request
        // misses again and re-adds.
        new()
        {
            Id = "cache-refresh",
            Dwell = 1f,
            Steps =
            [
                new("request", "own"),
                new("rewind", "31000"),
                new("request", "own"),
                new("rewind", "31000"),
                new("purge"),
                new("request", "own"),
            ],
        },
        // The foreign handle with a land service: the stock local connector
        // answers null (2331-2333), the null is cached and nothing is sent. The
        // call's arguments are recorded: the parsed handle, x and y of the
        // requested id.
        new() { Id = "remote-with-connector", LandService = true, Steps = [new("request", "foreign")] },
        // The foreign handle without one: RequestModuleInterface answers null
        // and the pin's NRE at 2331 escapes the handler — nothing is cached,
        // because the Add at 2339 never runs.
        new() { Id = "remote-without-connector", Steps = [new("request", "foreign")] },
        // The clipped lookup clamps: x = 300 is past the 256 m region, the
        // round-and-clamp takes 255 (987-995) and finds the east parcel where
        // a truncating lookup would refuse. The reply's GlobalX is the world
        // loc plus the PARSED x, not the clipped one.
        new() { Id = "clipped-clamp", Cells = "east", Name = "East Land", Steps = [new("request", "point:300,100")] },
        // The world-loc modulo: the HACK RegionInfo (2362-2367) round-trips
        // WorldLocX through the setter's *256 and the getter's /256, so a world
        // loc above 2^24 keeps only its low 24 bits and GlobalX follows.
        new() { Id = "world-loc-modulo", WorldLocX = (1u << 24) + 512, Steps = [new("request", "point:100,100")] },
        // The zero user location falls back to the box centre, (AABBMax +
        // AABBMin) * 0.5 (3855-3860 at LLClientView.cs); the z sources are the
        // case's box, -10 and 20, so the centre is 5.
        new() { Id = "user-location-zero-box-centre", AabbMin = [8f, 8f, -10f], AabbMax = [120f, 120f, 20f] },
        // The text fields, and what the cap counts. The three ASCII cases below
        // record where the pinned conversion stops: the name at 63 bytes with
        // the NUL (`Utils.StringToBytes` at 63), the description at 255 (at
        // 255), and a NUL character in the source ending the name early with
        // the terminator appended. The wide cases carry two-byte characters, so
        // the recording settles whether the cap counts bytes or characters and
        // whether a cut lands inside one: 200 U+00E9 are 400 UTF-8 bytes and a
        // 62-byte room holds 31 of them whole, while 30 U+4E2D are 90 bytes and
        // a 62-byte room holds 20 of them with two bytes left over.
        new() { Id = "name-cut", Name = new string('N', 100) },
        new() { Id = "desc-cut", Desc = new string('D', 300) },
        new() { Id = "name-nul", Name = "ab\0cd" },
        new() { Id = "name-wide", Name = new string('é', 200) },
        new() { Id = "name-straddle", Name = new string('中', 30) },
        new() { Id = "desc-wide", Desc = new string('é', 200) },
        new() { Id = "desc-straddle", Desc = new string('中', 100) },
        // The one-argument sim name carries no cap of its own (3862): what the
        // packet serializer does with the 301 bytes a 300-character region name
        // produces is recorded as it happens, datagram or throw alike. The wide
        // region name is 401 bytes, so the length byte that truncates carries a
        // different value and the data behind it is two-byte characters.
        new() { Id = "simname-long", RegionName = new string('R', 300) },
        new() { Id = "simname-wide", RegionName = new string('é', 200) },
        // The auction id cast: (int)land.AuctionID (3866) turns uint
        // 4294967295 into -1.
        new() { Id = "auction-wrap", AuctionId = uint.MaxValue },
    ];

    sealed class FixtureScene(RegionInfo info, IConfigSource config) : Scene(info)
    {
        protected override IConfigSource GetConfig() => config;
    }

    /// <summary>
    /// The stock local connector's answer for a foreign handle:
    /// <c>GetLandData</c> returns null and the handler caches that null
    /// (2331-2339). The interface has the one method (ILandService.cs 33-36);
    /// the call's arguments are recorded so the fixture shows what the remote
    /// branch passes.
    /// </summary>
    sealed class NullLandService : ILandService
    {
        public readonly List<object[]> Calls = new();

        public LandData GetLandData(UUID scopeID, ulong regionHandle, uint x, uint y, out byte regionAccess)
        {
            Calls.Add([scopeID, regionHandle, x, y]);
            regionAccess = 0;
            return null;
        }
    }

    static object Observe(Case c)
    {
        CacheApi.Clear.Invoke(CacheApi.Instance, null);

        var info = new RegionInfo
        {
            RegionName = c.RegionName,
            ScopeID = Scope,
            RegionSizeX = RegionSize,
            RegionSizeY = RegionSize,
            WorldLocX = c.WorldLocX,
            WorldLocY = c.WorldLocY,
        };
        info.RegionSettings.Maturity = c.Maturity;

        var config = new IniConfigSource();
        config.AddConfig("Startup");
        if (c.DwellModule)
        {
            config.AddConfig("Dwell");
            config.Configs["Dwell"].Set("DwellModule", "DefaultDwellModule");
        }

        var scene = new FixtureScene(info, config);

        var module = new LandManagementModule();
        module.Initialise(config);
        module.AddRegion(scene);
        module.RegionLoaded(scene);

        if (c.DwellModule)
        {
            var dwell = new DefaultDwellModule();
            dwell.Initialise(config);
            dwell.AddRegion(scene);
            dwell.RegionLoaded(scene);
            if (scene.RequestModuleInterface<IDwellModule>() is null)
                throw new InvalidOperationException("DefaultDwellModule did not register");
        }

        var service = new NullLandService();
        if (c.LandService)
            scene.RegisterModuleInterface<ILandService>(service);

        var land = new LandData
        {
            GlobalID = Id("c1"),
            Name = c.Name,
            Description = c.Desc,
            OwnerID = c.OwnerId is null ? ParcelOwner : new UUID(c.OwnerId),
            IsGroupOwned = c.GroupOwned,
        };
        if (c.ForSale)
            land.Flags |= (uint)ParcelFlags.ForSale;
        if (c.Dwell is { } dwellValue)
            land.Dwell = dwellValue;
        if (c.SalePrice is { } sale)
            land.SalePrice = sale;
        if (c.AuctionId is { } auction)
            land.AuctionID = auction;
        if (c.SnapshotId is { } snapshot)
            land.SnapshotID = new UUID(snapshot);
        if (c.UserLocation is { Length: 3 } at)
            land.UserLocation = new Vector3(at[0], at[1], at[2]);

        var parcel = new LandObject(land, scene) { LandBitmap = Bitmap(c.Cells) };
        if (module.AddLandObject(parcel) is null)
            throw new InvalidOperationException("AddLandObject refused the parcel");
        // The geometry pass inside AddLandObject (ForceUpdateLandInfo, 818)
        // writes Area and the AABB from the bitmap; the case's overrides land
        // after it, as an estate edit would.
        if (c.Area is { } area)
            parcel.LandData.Area = area;
        if (c.AabbMin is { Length: 3 } min)
            parcel.LandData.AABBMin = new Vector3(min[0], min[1], min[2]);
        if (c.AabbMax is { Length: 3 } max)
            parcel.LandData.AABBMax = new Vector3(max[0], max[1], max[2]);

        var steps = new List<object>();
        UUID lastId = parcel.LandData.FakeID;
        foreach (Step step in c.Steps)
        {
            switch (step.Kind)
            {
                case "request":
                {
                    UUID id = RequestId(step.Arg, scene, parcel);
                    lastId = id;
                    object cacheState = null;
                    (string datagram, string threw) = Capture(module, id, () => cacheState = CacheState(id));
                    steps.Add(new
                    {
                        action = step.Kind,
                        arg = step.Arg,
                        requested = id.ToString(),
                        parse = Parse(id),
                        datagram,
                        threw,
                        cache = cacheState,
                        stored = Stored(parcel.LandData),
                    });
                    break;
                }
                case "rename":
                {
                    // The edit path the estate tools drive: the module copies
                    // the data and REPLACES the stored object (254, 265), so a
                    // cached entry keeps the object it captured at the miss.
                    var renamed = parcel.LandData.Copy();
                    renamed.Name = step.Arg;
                    module.UpdateLandObject(parcel.LandData.LocalID, renamed);
                    steps.Add(new { action = step.Kind, arg = step.Arg, stored = Stored(parcel.LandData) });
                    break;
                }
                case "simname":
                    scene.RegionInfo.RegionName = step.Arg;
                    steps.Add(new { action = step.Kind, arg = step.Arg });
                    break;
                case "maturity":
                    scene.RegionInfo.RegionSettings.Maturity = int.Parse(step.Arg!);
                    steps.Add(new { action = step.Kind, arg = step.Arg });
                    break;
                case "rewind":
                {
                    // The cache's clock is the process stopwatch minus
                    // m_startTS (ExpiringCacheOS.cs 112, 185); moving the
                    // origin forward in time is the same as waiting.
                    CacheApi.Rewind(int.Parse(step.Arg!));
                    steps.Add(new { action = step.Kind, arg = step.Arg, cache = CacheState(lastId) });
                    break;
                }
                case "purge":
                    CacheApi.Purge.Invoke(CacheApi.Instance, [null]);
                    steps.Add(new { action = step.Kind, cache = CacheState(lastId) });
                    break;
                default:
                    throw new InvalidOperationException($"unknown step {step.Kind}");
            }
        }

        return new
        {
            id = c.Id,
            regionHandle = scene.RegionInfo.RegionHandle.ToString(),
            fakeId = parcel.LandData.FakeID.ToString(),
            localId = parcel.LandData.LocalID,
            steps = steps.ToArray(),
            stored = Stored(parcel.LandData),
            serviceCalls = service.Calls
                .Select(a => new
                {
                    scope = ((UUID)a[0]).ToString(),
                    handle = (ulong)a[1],
                    x = (uint)a[2],
                    y = (uint)a[3],
                })
                .ToArray(),
        };
    }

    static UUID RequestId(string arg, Scene scene, LandObject parcel) => arg switch
    {
        null or "own" => parcel.LandData.FakeID,
        "zero" => UUID.Zero,
        "bad64" => Bad64(),
        string s when s.StartsWith("bad-byte:", StringComparison.Ordinal) => BadByte(int.Parse(s["bad-byte:".Length..])),
        "foreign" => Util.BuildFakeParcelID(ForeignHandle, 100, 100),
        string s when s.StartsWith("point:", StringComparison.Ordinal) => Point(s, scene),
        _ => throw new InvalidOperationException($"unknown request {arg}"),
    };

    static UUID Point(string spec, Scene scene)
    {
        string[] parts = spec["point:".Length..].Split(',');
        if (parts.Length != 2
            || !uint.TryParse(parts[0], out uint x)
            || !uint.TryParse(parts[1], out uint y))
            throw new InvalidOperationException($"unknown point {spec}");
        return Util.BuildFakeParcelID(scene.RegionInfo.RegionHandle, x, y);
    }

    /// <summary>
    /// An id whose byte 9 is 64: x reads as 16384, the first position
    /// <c>ParseFakeParcelID</c> rejects (Util.cs 2517). Every other validation
    /// byte passes, so the rejection names the position check alone.
    /// </summary>
    static UUID Bad64()
    {
        var bytes = new byte[16];
        bytes[9] = 64;
        return new UUID(bytes, 0);
    }

    /// <summary>
    /// An id that fails <c>ParseFakeParcelID</c>'s validation at one byte
    /// (Util.cs 2509-2519): the all-zero base whose every other validation
    /// byte passes, with the named byte at a value the pin refuses — 64 where
    /// the check is <c>&lt; 64</c> (byte 13, the y position the byte-9 check
    /// mirrors), and 1 where it is <c>== 0</c> (bytes 0, 4, 14 and 15).
    /// </summary>
    static UUID BadByte(int index)
    {
        var bytes = new byte[16];
        bytes[index] = index == 13 ? (byte)64 : (byte)1;
        return new UUID(bytes, 0);
    }

    /// <summary>What the pin's own parser makes of the requested id.</summary>
    static object Parse(UUID id)
    {
        bool ok = Util.ParseFakeParcelID(id, out ulong handle, out uint x, out uint y);
        return new { ok, handle = handle.ToString(), x, y };
    }

    static bool[,] Bitmap(string cells)
    {
        int side = RegionSize / Constants.LandUnit;
        var bitmap = new bool[side, side];
        for (int y = 0; y < side; y++)
            for (int x = 0; x < side; x++)
                bitmap[x, y] = cells switch
                {
                    "all" => true,
                    "west" => x < side / 2,
                    "east" => x >= side / 2,
                    "none" => false,
                    _ => throw new InvalidOperationException($"unknown cells {cells}"),
                };
        return bitmap;
    }

    /// <summary>
    /// The stored parcel's fields, every one the reply reads (3836-3868) or
    /// the cache entry carries, recorded per step so the wire tests can
    /// reconstruct an input and see the dwell write-back land.
    /// </summary>
    static object Stored(LandData land) => new
    {
        localId = land.LocalID,
        globalId = land.GlobalID.ToString(),
        name = land.Name,
        description = land.Description,
        ownerId = land.OwnerID.ToString(),
        isGroupOwned = land.IsGroupOwned,
        flags = land.Flags,
        area = land.Area,
        dwell = land.Dwell,
        salePrice = land.SalePrice,
        auctionId = land.AuctionID,
        snapshotId = land.SnapshotID.ToString(),
        fakeId = land.FakeID.ToString(),
        userLocation = new[] { land.UserLocation.X, land.UserLocation.Y, land.UserLocation.Z },
        aabbMin = new[] { land.AABBMin.X, land.AABBMin.Y, land.AABBMin.Z },
        aabbMax = new[] { land.AABBMax.X, land.AABBMax.Y, land.AABBMax.Z },
    };

    /// <summary>The cached entry's payload, <c>ExtendedLandData</c> by field.</summary>
    static object Payload(object ext)
    {
        Type type = ext.GetType();
        object land = type.GetField("LandData").GetValue(ext);
        return new
        {
            regionHandle = (ulong)type.GetField("RegionHandle").GetValue(ext),
            x = (uint)type.GetField("X").GetValue(ext),
            y = (uint)type.GetField("Y").GetValue(ext),
            regionAccess = (byte)type.GetField("RegionAccess").GetValue(ext),
            land = land is null ? null : Stored((LandData)land),
        };
    }

    static object CacheState(UUID id)
    {
        object cache = CacheApi.Instance;
        int count = (int)CacheApi.Count.GetValue(cache);
        bool hasId = (bool)CacheApi.ContainsKey.Invoke(cache, [id]);
        int? expireAfterMs = ExpireAfter(cache, id);
        var args = new object[] { id, null };
        object payload = null;
        if ((bool)CacheApi.TryGetValue.Invoke(cache, args) && args[1] is not null)
            payload = Payload(args[1]);
        return new { count, hasId, expireAfterMs, payload };
    }

    /// <summary>
    /// How far past the cache's clock the entry expires, in whole seconds.
    /// A future expiry records its whole seconds; a past-due entry records
    /// -1000, the first whole second past due. The pin's clock is a process
    /// stopwatch, so the exact difference carries the harness's elapsed time
    /// between the Add and this read — rounding keeps a 30000 ms TTL exact,
    /// and the sentinel keeps a rewound entry's overshoot, which is the
    /// harness's and not the pin's behaviour, out of the fixture that verify
    /// compares byte for byte.
    /// </summary>
    static int? ExpireAfter(object cache, UUID id)
    {
        var control = (System.Collections.IDictionary)CacheApi.ExpireControl.GetValue(cache);
        if (!control.Contains(id))
            return null;
        int expireRel = (int)control[id];
        int now = (int)(Util.GetTimeStampMS() - (double)CacheApi.StartTS.GetValue(cache));
        int delta = expireRel - now;
        return delta >= 0 ? (int)Math.Round(delta / 1000.0) * 1000 : -1000;
    }

    static readonly MethodInfo Handler = typeof(LandManagementModule)
        .GetMethod("ClientOnParcelInfoRequest", BindingFlags.Instance | BindingFlags.NonPublic);

    /// <summary>
    /// One request through the pin's own UDP stack: the handler runs, the
    /// queued Land packet is released by hand, <paramref name="afterSend"/>
    /// runs, and the datagram is read off a loopback socket. Returns the hex
    /// datagram or null when nothing went out, and the exception the handler
    /// threw, if any.
    /// </summary>
    static (string Datagram, string Threw) Capture(LandManagementModule module, UUID id, Action afterSend)
    {
        if (Handler is null)
            throw new InvalidOperationException("ClientOnParcelInfoRequest was not found");

        using var listener = new UdpClient(new IPEndPoint(IPAddress.Loopback, 0));
        var remote = (IPEndPoint)listener.Client.LocalEndPoint;
        using var serverSocket = new Socket(AddressFamily.InterNetwork, SocketType.Dgram, ProtocolType.Udp);
        serverSocket.Bind(new IPEndPoint(IPAddress.Loopback, 0));
        var server = (LLUDPServer)RuntimeHelpers.GetUninitializedObject(typeof(LLUDPServer));
        SetMember(server, "m_udpSocket", serverSocket);
        var rates = new ThrottleRates(new IniConfigSource(new StringReader("")));
        var parent = new TokenBucket(null, rates.Total, rates.Total);
        var client = new LLUDPClient(server, rates, parent, 1, UUID.Zero, remote, 0, 0);
        if (!client.IsConnected)
            throw new InvalidOperationException("client is not connected");
        // The region's LLClientView subscribes the client's HasUpdates event
        // (LLClientView.cs 544) before the pump runs DequeueOutgoing; an
        // uninitialized view never wires it, and the queue-empty check would
        // invoke the null delegate. A no-op answers it: OnQueueEmpty stays
        // null, so the callback body never runs and the capture is untouched.
        client.HasUpdates += _ => true;
        TopUpBuckets(client);

        var view = (LLClientView)RuntimeHelpers.GetUninitializedObject(typeof(LLClientView));
        SetMember(view, "m_udpServer", server);
        SetMember(view, "m_udpClient", client);
        SetMember(view, "m_agentId", AgentId);

        string threw = null;
        try
        {
            Handler.Invoke(module, [view, id]);
        }
        catch (TargetInvocationException error) when (error.InnerException is not null)
        {
            threw = error.InnerException.GetType().FullName;
        }

        // The reply queues on the Land category; the region's pump thread
        // would release it on its next pass. Driven by hand here, the bytes
        // are the pin's: SendPacketFinal writes the sequence (1 on a fresh
        // client) and sends.
        client.DequeueOutgoing();

        // The cache observation runs before the receive's wait: the entry's
        // expiry is the handler's own clock reading, and a no-answer
        // request's wait would otherwise land between the Add and the read.
        afterSend();

        string datagram = null;
        listener.Client.ReceiveTimeout = 500;
        try
        {
            IPEndPoint from = new(IPAddress.Any, 0);
            datagram = Convert.ToHexString(listener.Receive(ref from)).ToLowerInvariant();
        }
        catch (SocketException)
        {
            // Nothing went out: the handler found no data, or it threw.
        }
        return (datagram, threw);
    }

    static readonly FieldInfo TokenCount = typeof(TokenBucket)
        .GetField("m_tokenCount", BindingFlags.Instance | BindingFlags.NonPublic);

    static readonly FieldInfo Categories = typeof(LLUDPClient)
        .GetField("m_throttleCategories", BindingFlags.Instance | BindingFlags.NonPublic);

    /// <summary>
    /// The empty-config <c>ThrottleRates</c> skip their first drip for a
    /// second and the Land burst is smaller than one packet, so a queued
    /// reply would sit until the drip arrives. The harness tops the buckets
    /// up and releases the queue by hand; the throttle decides when a packet
    /// goes out, never what goes out, so the captured bytes are untouched.
    /// </summary>
    static void TopUpBuckets(LLUDPClient client)
    {
        foreach (TokenBucket bucket in (TokenBucket[])Categories.GetValue(client))
            TokenCount.SetValue(bucket, 1000f);
    }

    static void SetMember(object target, string name, object value)
    {
        for (Type cursor = target.GetType(); cursor != null; cursor = cursor.BaseType)
        {
            FieldInfo field = cursor.GetField(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (field != null)
            {
                field.SetValue(target, value);
                return;
            }
        }
        throw new InvalidOperationException(name + " was not found");
    }

    /// <summary>
    /// The module's static cache (LandManagementModule.cs 99), by reflection:
    /// <c>ExtendedLandData</c> is internal and the expiry bookkeeping is
    /// private, but the entries, their expiries and the clock origin are all
    /// observable from here.
    /// </summary>
    static class CacheApi
    {
        public static readonly object Instance = typeof(LandManagementModule)
            .GetField("m_parcelInfoCache", BindingFlags.Static | BindingFlags.NonPublic)
            .GetValue(null);

        public static readonly Type Type = Instance.GetType();

        public static readonly Type ValueType = Type.GetGenericArguments()[1];

        public static readonly MethodInfo Clear = Type.GetMethod("Clear");

        public static readonly PropertyInfo Count = Type.GetProperty("Count");

        public static readonly MethodInfo ContainsKey = Type.GetMethod("ContainsKey", [typeof(UUID)]);

        public static readonly MethodInfo TryGetValue =
            Type.GetMethod("TryGetValue", [typeof(UUID), ValueType.MakeByRefType()]);

        public static readonly FieldInfo ExpireControl =
            Type.GetField("m_expireControl", BindingFlags.Instance | BindingFlags.NonPublic);

        public static readonly FieldInfo StartTS =
            Type.GetField("m_startTS", BindingFlags.Instance | BindingFlags.NonPublic);

        public static readonly MethodInfo Purge =
            Type.GetMethod("Purge", BindingFlags.Instance | BindingFlags.NonPublic);

        public static void Rewind(int ms) =>
            StartTS.SetValue(Instance, (double)StartTS.GetValue(Instance) - ms);
    }

    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: ParcelInfoOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        Culture.SetCurrentCulture();
        Culture.SetDefaultCurrentCulture();
        // AddRegion's RegisterCommands reads MainConsole.Instance.Commands
        // (2698-2700); the pin's own test console answers it.
        MainConsole.Instance ??= new MockConsole();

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
                    parcelOwner = ParcelOwner.ToString(),
                    agent = AgentId.ToString(),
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
            Console.Error.WriteLine($"parcel-info: {error}");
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
                Console.Error.WriteLine($"parcel-info: missing fixture {path}");
                return 1;
            }
            string storedText = File.ReadAllText(path).ReplaceLineEndings("\n");
            if (storedText != json)
            {
                Console.Error.WriteLine("parcel-info: fixture differs from the pinned observation");
                return 1;
            }
        }
        Console.WriteLine($"parcel-info: {count} cases {args[0]} passed");
        return 0;
    }
}