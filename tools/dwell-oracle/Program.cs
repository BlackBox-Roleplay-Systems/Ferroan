// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Dwell module observations for Q654 (P5.12b): which `[Dwell]` config turns
// the module on, what it subscribes, and the `ParcelDwellReply` the pinned
// stack puts on the wire for a live parcel — silence for a missing one.
//
// The pin's own code decides every recorded value (all lines at Pin10
// 7dbaf74dd6):
//   DefaultDwellModule.Initialise (DwellModule.cs 52-63) reads the `[Dwell]`
//     section through Nini and compares `DwellModule` with
//     `DefaultDwellModule`, the absent key taking the `GetString` default,
//   DefaultDwellModule.AddRegion / RegionLoaded / OnNewClient (65-95)
//     register the module and subscribe `OnParcelDwellRequest`,
//   DefaultDwellModule.ClientOnParcelDwellRequest (97-106) answers a live
//     parcel and stays silent for a missing one or a null `LandData`,
//   LandObject.SetLandBitmap (1342) runs ForceUpdateLandInfo (1188) and the
//     UpdateGeometryValues walk (1203-1332), which packs `FakeID` with
//     Util.BuildFakeParcelID — (0, 0) for the empty bitmap (1271), the last
//     set cell times LandUnit otherwise (1292),
//   LLClientView.HandleParcelDwellRequest (LLClientView.cs 11006-11009)
//     fires the event with the request's `Data.LocalID`, the only field it
//     reads, and
//   LLClientView.SendParcelDwellReply (4437-4450) writes the packet on the
//     Land category; the real LLUDPClient and LLUDPServer send path puts the
//     datagram on the wire — the world-map oracle's harness, whose
//     SendMapBlock capture proved the same category.
// The scene is a real `Scene` over a real `RegionInfo` (the parcel-props
// oracle's FixtureScene), the client a real `LLClientView` shell over the
// module's own subscription, and the land channel a recording proxy so the
// stored `LandData` is the one the pin hands to the handler. Nothing here
// reimplements the decision; the walk's fake-id packing is ground-truthed
// separately by tools/parcel-id-oracle (fixtures/parcel-id).
//
// Two recordings come out of fixtures/dwell/: observations.json (one case
// per row: the config text, the parcels, the request, and what the pin
// answered) and reply.bin / reply.txt / reply.sha256 (the "dwell-sent"
// case's datagram, captured off the socket). Ordinary `cargo xtask check`
// does not run this; `cargo xtask dwell verify` does, and live.yml gates it.
// See README.md.

using System.Globalization;
using System.Net;
using System.Net.Sockets;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using Nini.Config;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
// Both namespaces name a RegionInfo; the pin's is the one the module and the
// scene read (the money oracle's alias, for the same collision).
using RegionInfo = OpenSim.Framework.RegionInfo;
using TokenBucket = OpenSim.Region.ClientStack.LindenUDP.TokenBucket;

namespace Ferroan.DwellOracle;

static class Program
{
    const int RegionSize = 256;

    /// The fixture region's world location: 256 * 256 metres, so its handle
    /// is `Util.UIntsToLong(65536, 65536)` = 281474976776192 — the handle
    /// the land fixtures carry (RegionInfo.cs 427-429, Util.cs 398).
    const uint WorldLoc = 65536;

    /// The agent the capture carries. The digits repeat, so the wire bytes,
    /// the string spelling and the Rust test's `Uuid` cannot disagree about
    /// byte order — the money oracle's `0x1111…` agent, for the same reason.
    static readonly UUID Agent = new("66666666666666666666666666666666");
    static readonly UUID Session = new("00000000000000000000000000000002");

    /// A case config's marker for the shipped `[Dwell]` section, read from
    /// the checkout's RegionServerDefaults.ini 2969-2971 at run time.
    const string Shipped = "@shipped";

    /// The two packet identities the template fixes (message_template.msg
    /// 4937 and 4954): both reliable and unencoded, the request carrying the
    /// agent ids the UDP gate validates before the handler table fires it
    /// (LLUDPServer.cs 1327-1330, the money oracle's MoneyBalanceRequest
    /// shape) and the reply validating none. Main asserts the classes agree.
    static readonly ParcelDwellRequestPacket RequestProbe = new();
    static readonly ParcelDwellReplyPacket ReplyProbe = new();

    /// One parcel the case stores: a local id, a dwell, and the inclusive
    /// cell rectangles `(x0, y0, x1, y1)` of its bitmap. An empty rect list
    /// is the empty-bitmap parcel (LandObject.cs 1264-1275).
    record DwellParcel(int LocalId, float Dwell, int[][] Rects);

    /// One observation input: the config text, the parcels, the request's
    /// local id, and whether the frame replay can answer the case at all.
    /// `NullLandData` marks the case whose land object's `LandData` getter
    /// answers null — a state the frame's map cannot hold, because a stored
    /// parcel is its own land data — so that case records the pin's silence
    /// and the replay skips it.
    record DwellCase(
        string Name,
        string Config,
        DwellParcel[] Parcels,
        int RequestLocalId,
        bool Replayable = true,
        bool NullLandData = false);

    static readonly DwellCase[] Cases =
    [
        // The `[Dwell]` verdicts (DwellModule.cs 52-63): the section absent
        // (the field initializer, 40), the shipped section verbatim, the
        // section with the key absent (the `GetString` default), a
        // comment-only section, another module's name, an empty value, and
        // copies of the key in the two sections that are not `[Dwell]`. The
        // casing probes record what Nini does with a differently-cased key
        // or section — `Configs["Dwell"]` and `GetString("DwellModule", …)`
        // read the names as the module spells them — so the Rust loader
        // agrees with the record rather than with an assumption.
        new("section-absent", "", [], 1),
        new("shipped-section", Shipped, [], 1),
        new("key-absent", "[Dwell]\n", [], 1),
        new("comment-only", "[Dwell]\n    ;; nothing set\n", [], 1),
        new("other-module", "[Dwell]\n    DwellModule = SampleDwellModule\n", [], 1),
        new("empty-value", "[Dwell]\n    DwellModule =\n", [], 1),
        new("key-case-miss", "[Dwell]\n    dwellmodule = SampleDwellModule\n", [], 1),
        new("section-case-miss", "[dwell]\n    DwellModule = DefaultDwellModule\n", [], 1),
        new("startup-copy", "[Startup]\n    DwellModule = DefaultDwellModule\n", [], 1),
        new("modules-copy", "[Modules]\n    DwellModule = DefaultDwellModule\n", [], 1),
        // The replies. "dwell-sent" is the capture: the shipped section, one
        // parcel covering the region (local id 1, dwell 90) and a request
        // for it — the walk's last cell (63, 63) packs (252, 252) into the
        // fake id, and the datagram lands in fixtures/dwell/reply.*.
        new("dwell-sent", Shipped, [new DwellParcel(1, 90f, [[0, 0, 63, 63]])], 1),
        // Two parcels side by side: the west one (cells x 0-31, y 0-63)
        // ends its walk at (31, 63) and packs (124, 252); the east one
        // (x 32-63) ends at (63, 63) and packs (252, 252). Each request
        // answers its own parcel's id and dwell, so a handler that answers
        // the first parcel for every request, or one region-wide fake id,
        // fails one of the two.
        new("two-parcels-west", Shipped,
            [new DwellParcel(1, 45.5f, [[0, 0, 31, 63]]), new DwellParcel(2, 90f, [[32, 0, 63, 63]])], 1),
        new("two-parcels-east", Shipped,
            [new DwellParcel(1, 45.5f, [[0, 0, 31, 63]]), new DwellParcel(2, 90f, [[32, 0, 63, 63]])], 2),
        // The L shape: the column x=0 (y 0-63) and the row y=0 (x 0-31).
        // The walk keeps the last set cell in x-outer/y-inner order —
        // (31, 0) — and packs (124, 0), not the bounding box's corner
        // (124, 252) nor the walk's first cell (0, 0).
        new("l-shape", Shipped, [new DwellParcel(1, 30.5f, [[0, 0, 0, 63], [0, 0, 31, 0]])], 1),
        // The empty bitmap: UpdateGeometryValues' tempArea==0 branch
        // (1264-1275) packs (0, 0) and leaves Area 0; the reply still
        // carries the parcel's dwell.
        new("empty-bitmap", Shipped, [new DwellParcel(1, 75f, [])], 1),
        // The silences: a request for a local id the channel does not hold
        // (`GetLandObject` null, DwellModule.cs 99-102), and a land object
        // whose `LandData` getter answers null (103-105). The second state
        // the frame's map cannot hold, so its case records the pin and the
        // replay skips it.
        new("missing-parcel", Shipped, [new DwellParcel(1, 90f, [[0, 0, 63, 63]])], 99),
        new("null-land-data", Shipped, [new DwellParcel(1, 90f, [[0, 0, 63, 63]])], 1,
            Replayable: false, NullLandData: true),
    ];

    /// A land object whose `LandData` getter answers null: the ILandObject
    /// the pin's handler reads at 103 and finds empty at 104.
    static readonly ILandObject NullLand = InputProxy.For<ILandObject>((m, a) =>
        m == "get_LandData" ? null : throw Unexpected(m));

    sealed class FixtureScene(RegionInfo info, IConfigSource config) : Scene(info)
    {
        protected override IConfigSource GetConfig() => config;
    }

    /// What the pin answered for one case: the module's registration, the
    /// subscription `TriggerOnNewClient` made, the reply the wire carried
    /// (null when the socket stayed quiet), and the reply's raw datagram for
    /// the capture case.
    sealed record Observed(bool Registered, bool Subscribed, DwellReply Reply, byte[] Raw);

    /// The reply's decoded fields, the three the template's Data block
    /// carries besides the agent the harness set.
    sealed record DwellReply(int LocalId, string ParcelId, float Dwell);

    static Observed Observe(DwellCase c, string shipped)
    {
        string configText = c.Config == Shipped ? shipped : c.Config;
        var ini = LoadIni(configText);
        var info = new RegionInfo
        {
            RegionName = "Fixture",
            RegionSizeX = RegionSize,
            RegionSizeY = RegionSize,
            WorldLocX = WorldLoc,
            WorldLocY = WorldLoc,
        };
        var scene = new FixtureScene(info, ini);
        var module = new DefaultDwellModule();
        module.Initialise(ini);
        module.AddRegion(scene);
        bool registered = scene.RequestModuleInterface<IDwellModule>() != null;
        module.RegionLoaded(scene);

        // The stored parcels: real LandObjects whose bitmaps the pin's walk
        // turns into fake ids (the module is registered first, so the
        // constructor's `RequestModuleInterface<IDwellModule>` reads it the
        // way a live region would).
        var parcels = new Dictionary<int, LandObject>();
        foreach (DwellParcel p in c.Parcels)
        {
            var parcel = new LandObject(new LandData { LocalID = p.LocalId, Dwell = p.Dwell }, scene);
            parcel.SetLandBitmap(Bitmap(p));
            parcels[p.LocalId] = parcel;
        }
        // The channel answers the pin's `GetLandObject(int localID)`
        // (ILandChannel.cs 78): a stored parcel, or null. The proxy is the
        // lookup container a live LandChannel is; every decision below it is
        // the pin's.
        scene.LandChannel = InputProxy.For<ILandChannel>((m, a) =>
        {
            if (m != "GetLandObject" || a.Length != 1 || a[0] is not int localId)
                throw Unexpected(m);
            if (c.NullLandData)
                return NullLand;
            return parcels.TryGetValue(localId, out LandObject found) ? found : null;
        });

        using var harness = new WireHarness(Agent, Session);
        scene.EventManager.TriggerOnNewClient(harness.View);
        bool subscribed = harness.Subscribed;
        if (subscribed != registered)
        {
            throw new InvalidOperationException(
                $"{c.Name}: subscribed {subscribed} while registered {registered}");
        }

        var request = new ParcelDwellRequestPacket();
        request.AgentData.AgentID = Agent;
        request.AgentData.SessionID = Session;
        request.Data.LocalID = c.RequestLocalId;
        FireDwellRequest(harness.View, request);
        harness.Drain();
        byte[][] sent = harness.Receive(400);
        if (sent.Length > 1)
        {
            throw new InvalidOperationException(
                $"{c.Name}: the pin answered with {sent.Length} datagrams");
        }
        if (sent.Length == 0)
            return new Observed(registered, subscribed, null, null);

        byte[] raw = sent[0];
        Packet decoded = Decode(raw);
        if (decoded.GetType() != typeof(ParcelDwellReplyPacket))
        {
            throw new InvalidOperationException(
                $"{c.Name}: the datagram decoded to {decoded.GetType().Name}");
        }
        var reply = (ParcelDwellReplyPacket)decoded;
        RequireHeader(reply, ReplyProbe);
        RequireID(reply.AgentData.AgentID, Agent, "the reply's agent");
        if (reply.Data.LocalID != c.RequestLocalId)
        {
            throw new InvalidOperationException(
                $"{c.Name}: the reply echoed local id {reply.Data.LocalID}");
        }
        // The wire's parcel id and dwell are the stored parcel's own: the
        // walk's fake id and the dwell the case set, read back through the
        // LandData the module holds. A reply for a parcel the channel does
        // not hold cannot be checked and means the guard at 100 failed.
        parcels.TryGetValue(c.RequestLocalId, out LandObject stored);
        if (c.NullLandData || stored is null)
        {
            throw new InvalidOperationException(
                $"{c.Name}: answered for a parcel the channel does not hold");
        }
        if (!reply.Data.ParcelID.Equals(stored.LandData.FakeID))
        {
            throw new InvalidOperationException(
                $"{c.Name}: the reply's parcel id is not the walk's fake id");
        }
        if (reply.Data.Dwell != stored.LandData.Dwell)
        {
            throw new InvalidOperationException(
                $"{c.Name}: the reply's dwell is not the stored dwell");
        }
        return new Observed(
            registered, subscribed,
            new DwellReply(reply.Data.LocalID, reply.Data.ParcelID.ToString(), reply.Data.Dwell),
            raw);
    }

    /// The request fired the way the handler table does it: the entry at
    /// LLClientView.cs 8639 registers HandleParcelDwellRequest with id
    /// validation (the table's `true`; LLUDPServer.cs 1327-1330 validates
    /// the packet's ids against the circuit before dispatch, which this
    /// harness bypasses — the circuit tests cover that gate), and the
    /// handler (11006-11009) casts the packet and fires
    /// OnParcelDwellRequest with Data.LocalID, the only field it reads.
    static void FireDwellRequest(LLClientView view, ParcelDwellRequestPacket request)
    {
        MethodInfo handler = typeof(LLClientView).GetMethod(
            "HandleParcelDwellRequest", BindingFlags.Static | BindingFlags.NonPublic);
        if (handler == null)
            throw new InvalidOperationException("HandleParcelDwellRequest was not found");
        handler.Invoke(null, new object[] { view, request });
    }

    static bool[,] Bitmap(DwellParcel p)
    {
        int side = RegionSize / Constants.LandUnit;
        var bitmap = new bool[side, side];
        foreach (int[] rect in p.Rects)
        {
            if (rect.Length != 4)
                throw new InvalidOperationException($"{p.LocalId}: a rect carries four cells");
            for (int x = rect[0]; x <= rect[2]; x++)
            {
                for (int y = rect[1]; y <= rect[3]; y++)
                {
                    if (x < 0 || y < 0 || x >= side || y >= side)
                        throw new InvalidOperationException(
                            $"{p.LocalId}: a rect reaches past the region");
                    bitmap[x, y] = true;
                }
            }
        }
        return bitmap;
    }

    static Exception Unexpected(string method) =>
        new InvalidOperationException($"unexpected service call {method}");

    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: DwellOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        Culture.SetCurrentCulture();
        Culture.SetDefaultCurrentCulture();

        // The packet identities the template fixes: the request carries both
        // agent ids and the class validates them; the reply validates none;
        // both are 218/219, reliable and unencoded. A pin or package move
        // that changes one stops the oracle instead of silently re-recording.
        if (!RequestProbe.NeedValidateIDs || RequestProbe.Header.ID != 218
            || !RequestProbe.Header.Reliable || RequestProbe.Header.Zerocoded)
        {
            Console.Error.WriteLine("ParcelDwellRequest moved its ids, validation or header");
            return 1;
        }
        if (ReplyProbe.NeedValidateIDs || ReplyProbe.Header.ID != 219
            || !ReplyProbe.Header.Reliable || ReplyProbe.Header.Zerocoded)
        {
            Console.Error.WriteLine("ParcelDwellReply moved its ids, validation or header");
            return 1;
        }
        ulong handle = Util.UIntsToLong(WorldLoc, WorldLoc);
        if (handle != 281474976776192UL)
        {
            Console.Error.WriteLine("UIntsToLong moved: " + handle);
            return 1;
        }

        // The assembly carries the reference root (the csproj's FerroanRef
        // property), so the shipped section comes from the same checkout the
        // build ran against. access_oracle binds that to the scratch clone at
        // the REFERENCES.md revision and checks it clean before this runs.
        string built = Assembly.GetExecutingAssembly()
            .GetCustomAttributes<AssemblyMetadataAttribute>()
            .FirstOrDefault(attribute => attribute.Key == "FerroanRef")?.Value;
        if (string.IsNullOrEmpty(built) || !Path.IsPathFullyQualified(built))
        {
            Console.Error.WriteLine("the sender assembly requires an absolute reference root");
            return 1;
        }
        string iniPath = Path.Combine(built,
            "OpenSim-Tranquillity/Source/OpenSim.Server.RegionServer/AppData/RegionServerDefaults.ini");
        if (!File.Exists(iniPath))
        {
            Console.Error.WriteLine("dwell: missing " + iniPath);
            return 1;
        }
        string shipped = IniSection(File.ReadAllText(iniPath), "Dwell");

        string dir = Path.GetFullPath(args[1]);
        string observationsPath = Path.Combine(dir, "observations.json");
        string json;
        string fieldText;
        string digest;
        byte[] raw;
        int count;
        try
        {
            var rows = new List<object>();
            Observed capture = null;
            foreach (DwellCase input in Cases)
            {
                Observed observed = Observe(input, shipped);
                if (input.Name == "dwell-sent")
                {
                    if (observed.Reply is null || observed.Raw is null)
                        throw new InvalidOperationException("the capture case answered nothing");
                    capture = observed;
                }
                rows.Add(new
                {
                    name = input.Name,
                    config = input.Config == Shipped ? shipped : input.Config,
                    parcels = input.Parcels
                        .Select(p => new { localId = p.LocalId, dwell = p.Dwell, rects = p.Rects })
                        .ToArray(),
                    request = new { localId = input.RequestLocalId },
                    replayable = input.Replayable,
                    observed = new
                    {
                        registered = observed.Registered,
                        subscribed = observed.Subscribed,
                        reply = observed.Reply is null
                            ? null
                            : new
                            {
                                localId = observed.Reply.LocalId,
                                parcelId = observed.Reply.ParcelId,
                                dwell = observed.Reply.Dwell,
                            },
                    },
                });
            }
            count = rows.Count;
            var fixture = new
            {
                revision = args[3],
                regionSize = RegionSize,
                handle,
                agent = Agent.ToString(),
                cases = rows,
            };
            var options = new JsonSerializerOptions
            {
                WriteIndented = true,
                PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
            };
            json = JsonSerializer.Serialize(fixture, options).ReplaceLineEndings("\n") + "\n";

            // The capture's text and digest: the money oracle's WriteCapture
            // less the volatile stack lines. The runtime, nini and
            // OpenMetaverse versions travel in the README, not the digested
            // file, so a host with the other installed runtime verifies the
            // same bytes (the digest covers this text and the datagram).
            DwellReply reply = capture.Reply;
            var text = new StringBuilder();
            text.Append("pin ").Append(args[3]).Append('\n');
            text.Append("sender LLClientView.HandleParcelDwellRequest DefaultDwellModule.ClientOnParcelDwellRequest LLClientView.SendParcelDwellReply LLUDPServer.SendPacketData LLUDPServer.SendPacketFinal\n");
            text.Append("agent ").Append(Agent)
                .Append(" session ").Append(Session)
                .Append(" local_id ").Append(reply.LocalId)
                .Append(" parcel_id ").Append(reply.ParcelId)
                .Append(" dwell ").Append(reply.Dwell.ToString("R", CultureInfo.InvariantCulture))
                .Append(" handle ").Append(handle).Append('\n');
            text.Append("header reliable ").Append(Bool(ReplyProbe.Header.Reliable))
                .Append(" zerocoded ").Append(Bool(ReplyProbe.Header.Zerocoded))
                .Append(" sequence 1 id ").Append(ReplyProbe.Header.ID).Append('\n');
            fieldText = text.ToString();
            using var hasher = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
            hasher.AppendData(Encoding.UTF8.GetBytes(fieldText));
            hasher.AppendData(capture.Raw);
            digest = Convert.ToHexString(hasher.GetHashAndReset()).ToLowerInvariant();
            raw = capture.Raw;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine($"dwell: {error}");
            return 1;
        }

        if (args[0] == "generate")
        {
            Directory.CreateDirectory(dir);
            File.WriteAllText(observationsPath, json);
            File.WriteAllBytes(Path.Combine(dir, "reply.bin"), raw);
            File.WriteAllText(Path.Combine(dir, "reply.txt"), fieldText);
            File.WriteAllText(Path.Combine(dir, "reply.sha256"), digest + "\n");
        }
        else
        {
            if (!File.Exists(observationsPath))
            {
                Console.Error.WriteLine($"dwell: missing fixture {observationsPath}");
                return 1;
            }
            string storedText = File.ReadAllText(observationsPath).ReplaceLineEndings("\n");
            if (storedText != json)
            {
                Console.Error.WriteLine("dwell: fixture differs from the pinned observation");
                return 1;
            }
            if (!File.ReadAllBytes(Path.Combine(dir, "reply.bin")).AsSpan().SequenceEqual(raw))
            {
                Console.Error.WriteLine("dwell: reply.bin differs from the pinned datagram");
                return 1;
            }
            if (File.ReadAllText(Path.Combine(dir, "reply.txt")) != fieldText)
            {
                Console.Error.WriteLine("dwell: reply.txt differs from the pinned capture text");
                return 1;
            }
            if (File.ReadAllText(Path.Combine(dir, "reply.sha256")).Trim() != digest)
            {
                Console.Error.WriteLine("dwell: reply.sha256 differs from the pinned digest");
                return 1;
            }
        }
        Console.WriteLine($"dwell: {count} cases {args[0]} passed");
        return 0;
    }

    static string Bool(bool value) => value ? "true" : "false";

    /// The datagram through the pin's own receive-side decoder
    /// (`Packet.BuildPacket`, the call `LLUDPServer` makes for every packet
    /// it reads), then the identity a fresh circuit's first packet must
    /// carry (the money oracle's CheckWire/Decode/RequireHeader).
    static Packet Decode(byte[] got)
    {
        if (got.Length < 10)
            throw new InvalidOperationException("datagram shorter than the header");
        int length = got.Length;
        // The zero decode expands zero-run escapes, so it can outgrow the
        // datagram; twice plus slack covers every run shape.
        byte[] zeroBuffer = new byte[got.Length * 2 + 16];
        Packet packet = Packet.BuildPacket(got, ref length, zeroBuffer);
        if (packet == null)
            throw new InvalidOperationException("the datagram did not decode to a known packet");
        return packet;
    }

    static void RequireHeader(Packet decoded, Packet probe)
    {
        if (decoded.Header.Sequence != 1)
            throw new InvalidOperationException("the capture is not sequence 1");
        if (decoded.Header.ID != probe.Header.ID)
            throw new InvalidOperationException($"id {decoded.Header.ID} is not {probe.Header.ID}");
        if (decoded.Header.Reliable != probe.Header.Reliable)
            throw new InvalidOperationException("the reliable flag moved");
        if (decoded.Header.Zerocoded != probe.Header.Zerocoded)
            throw new InvalidOperationException("the zerocoded flag moved");
        if (decoded.NeedValidateIDs != probe.NeedValidateIDs)
            throw new InvalidOperationException("the id validation moved");
    }

    static void RequireID(UUID actual, UUID expected, string what)
    {
        if (!actual.Equals(expected))
            throw new InvalidOperationException(what + " moved");
    }

    static IConfigSource LoadIni(string text)
    {
        // The pin reads its sections from files; the same reader takes the
        // text through a temp file rather than a stream constructor whose
        // load timing this oracle should not depend on (the money oracle's).
        string dir = Path.Combine(Path.GetTempPath(), "ferroan-dwell-oracle-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(dir);
        string path = Path.Combine(dir, "dwell.ini");
        File.WriteAllText(path, text);
        return new IniConfigSource(path);
    }

    static string IniSection(string text, string name)
    {
        string[] lines = text.Replace("\r\n", "\n").Split('\n');
        var section = new List<string>();
        bool inside = false;
        foreach (string line in lines)
        {
            if (line.StartsWith("[", StringComparison.Ordinal))
            {
                if (inside)
                    break;
                inside = line.Trim() == "[" + name + "]";
            }
            if (inside)
                section.Add(line);
        }
        if (!inside || section.Count == 0)
            throw new InvalidOperationException("no [" + name + "] section");
        return string.Join("\n", section) + "\n";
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
            PropertyInfo property =
                cursor.GetProperty(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (property != null && property.CanWrite)
            {
                property.SetValue(target, value);
                return;
            }
        }

        throw new InvalidOperationException(name + " was not found on " + target.GetType());
    }

    static object GetMember(object target, string name)
    {
        for (Type cursor = target.GetType(); cursor != null; cursor = cursor.BaseType)
        {
            FieldInfo field = cursor.GetField(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (field != null)
                return field.GetValue(target);
            PropertyInfo property =
                cursor.GetProperty(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (property != null)
                return property.GetValue(target);
        }

        throw new InvalidOperationException(name + " was not found on " + target.GetType());
    }

    /// <summary>
    /// One case's socket, server shell, client at sequence 1 and view shell:
    /// an uninitialized LLUDPServer over a bound socket, a real LLUDPClient
    /// with the stock throttle rates, and an uninitialized LLClientView
    /// carrying the two and the ids — the world-map oracle's harness. Every
    /// member is read back after it is set, through the same type walk
    /// <c>SetMember</c> writes through, so a name that resolves somewhere the
    /// write did not land cannot put a zero into the recording; one that
    /// resolves nowhere throws at the set.
    /// </summary>
    sealed class WireHarness : IDisposable
    {
        public LLClientView View { get; }
        readonly UdpClient Listener;
        readonly Socket ServerSocket;
        readonly LLUDPServer Server;
        readonly LLUDPClient Client;

        public WireHarness(UUID agent, UUID session)
        {
            Listener = new UdpClient(new IPEndPoint(IPAddress.Loopback, 0));
            IPEndPoint remote = (IPEndPoint)Listener.Client.LocalEndPoint;
            ServerSocket = new Socket(AddressFamily.InterNetwork, SocketType.Dgram, ProtocolType.Udp);
            ServerSocket.Bind(new IPEndPoint(IPAddress.Loopback, 0));
            Server = (LLUDPServer)RuntimeHelpers.GetUninitializedObject(typeof(LLUDPServer));
            SetMember(Server, "m_udpSocket", ServerSocket);
            var rates = new ThrottleRates(new IniConfigSource(new StringReader("")));
            TokenBucket parent = new(null, rates.Total, rates.Total);
            Client = new LLUDPClient(Server, rates, parent, 1, agent, remote, 0, 0);
            if (!Client.IsConnected)
                throw new InvalidOperationException("client is not connected");
            View = (LLClientView)RuntimeHelpers.GetUninitializedObject(typeof(LLClientView));
            SetMember(View, "m_udpServer", Server);
            SetMember(View, "m_udpClient", Client);
            SetMember(View, "m_agentId", agent);
            SetMember(View, "m_sessionId", session);
            // Every member set above is read back through the same type walk
            // SetMember writes through, in the same order, so a name that
            // resolves somewhere the write did not land throws here instead of
            // putting a zero into the recording. A name that resolves nowhere
            // never reaches this point: SetMember throws on it. The two object
            // members compare by reference, which is what was stored, and the
            // two ids are UUIDs, which compare by value.
            if (!ReferenceEquals(GetMember(Server, "m_udpSocket"), ServerSocket))
                throw new InvalidOperationException("m_udpSocket was not set");
            if (!ReferenceEquals(GetMember(View, "m_udpServer"), Server))
                throw new InvalidOperationException("m_udpServer was not set");
            if (!ReferenceEquals(GetMember(View, "m_udpClient"), Client))
                throw new InvalidOperationException("m_udpClient was not set");
            if (!agent.Equals(GetMember(View, "m_agentId")))
                throw new InvalidOperationException("m_agentId was not set");
            if (!session.Equals(GetMember(View, "m_sessionId")))
                throw new InvalidOperationException("m_sessionId was not set");
        }

        /// Whether `OnNewClient` subscribed the module: the event's
        /// compiler-generated backing field (LLClientView.cs 253 declares a
        /// plain event, so the field carries the subscription list).
        public bool Subscribed => GetMember(View, "OnParcelDwellRequest") != null;

        /// The client's outbox drain, in category order, through the
        /// server's own final send (the world-map oracle's Drain:
        /// `DequeueOutgoing` gates on throttle tokens a fresh bucket has
        /// none of, and the outboxes hold the packet regardless).
        /// `ThrottleOutPacketType.Land` is 1, and `SendPacketFinal` is
        /// internal, so both are reached by reflection.
        public void Drain()
        {
            MethodInfo send = typeof(LLUDPServer).GetMethod(
                "SendPacketFinal", BindingFlags.Instance | BindingFlags.NonPublic);
            if (send is null)
                throw new InvalidOperationException("SendPacketFinal was not found");

            Array outboxes = (Array)GetMember(Client, "m_packetOutboxes");
            for (int category = 0; category < outboxes.Length; ++category)
            {
                if (outboxes.GetValue(category) is not object box)
                    continue;
                MethodInfo dequeue = box
                    .GetType()
                    .GetMethods(BindingFlags.Instance | BindingFlags.Public)
                    .FirstOrDefault(method => method.Name == "Dequeue" && method.GetParameters().Length == 1);
                if (dequeue is null)
                    continue;
                for (int attempt = 0; attempt < 256; ++attempt)
                {
                    object[] arguments = [null];
                    if (!(bool)dequeue.Invoke(box, arguments))
                        break;
                    send.Invoke(Server, arguments);
                }
            }
        }

        /// The datagrams that arrive within the timeout; none is the
        /// silence the pin's guards record.
        public byte[][] Receive(int milliseconds)
        {
            var received = new List<byte[]>();
            Listener.Client.ReceiveTimeout = milliseconds;
            IPEndPoint from = new(IPAddress.Any, 0);
            while (true)
            {
                try
                {
                    received.Add(Listener.Receive(ref from));
                }
                catch (SocketException)
                {
                    break;
                }
            }
            return received.ToArray();
        }

        public void Dispose()
        {
            Listener.Dispose();
            ServerSocket.Dispose();
        }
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