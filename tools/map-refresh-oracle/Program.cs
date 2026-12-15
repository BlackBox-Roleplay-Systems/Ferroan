// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q740 (P5.18f): the estate `refreshmapvisibility` command's observations
// from the pinned client stack. The row names these C# sites; every
// observation here runs the pin's own code.
//
// The observations run the pin's own `LLClientView.HandleEstateOwnerMessage`
// (LLClientView.cs 11017-11341) through reflection over a real scene from
// the pin's own test harness (`SceneHelpers.SetupScene`), the real
// `DefaultPermissionsModule` gate, the real `Scene.RegenerateMaptileAndReregister`
// (Scene.cs 6481-6499) and the real `SendAlertMessage` (LLClientView.cs
// 3186-3193) out through a real `LLUDPClient` and `LLUDPServer` to a bound
// socket, where each datagram is decoded back through the pin's own
// `Packet.BuildPacket` before it is recorded. The world map module and the
// grid service are the pin's own interfaces with recording stand-ins: the
// module's `GenerateMaptile` count is the readout of "the regeneration ran"
// and its throw switch, and the grid's `RegisterRegion` error string drives
// the pin's exception path (Scene.cs 6493-6495). The shared cooldown static
// `m_lastMapRegenTime` (LLClientView.cs 11015) is set through reflection
// before every case, exactly the lever the row's two-minute wait needs.
//
// The `mapkey` rows measure the registration check behind the case's first
// gate: the pin's own `WorldMapModule` and `HGWorldMapModule`, each
// `Initialise`d over a Nini config built here, with both instances'
// `m_Enabled` recorded — the flag `AddRegion`'s registration (and the case's
// `RequestModuleInterface`) reads, and the config parser's flag mirrors.
//
// generate writes fixtures/map-refresh/{cases.txt,digest.txt,revision.txt};
// verify recomputes and compares. The recording carries no clock reading:
// the age cases set the static a stated number of seconds behind
// `Util.GetTimeStamp()` and record the decision, never the timestamp.
using System.Net;
using System.Net.Sockets;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Security.Cryptography;
using System.Text;
using Nini.Config;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.CoreModules.World.Permissions;
using OpenSim.Region.CoreModules.World.WorldMap;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;
using OpenSim.Tests.Common;
// The pin's `IGridService` names its own namespace's `GridRegion`, which the
// OpenMetaverse package also carries; the alias picks the one the interface
// signs, as the pin's own file does by same-namespace precedence.
using GridRegion = OpenSim.Services.Interfaces.GridRegion;
using TokenBucket = OpenSim.Region.ClientStack.LindenUDP.TokenBucket;

public static class Program
{
    static readonly UUID RegionId = UUID.Parse("00000000-0000-0000-0000-000000000074");
    static readonly UUID OwnerId = UUID.Parse("00000000-0000-0000-0000-00000000002a");
    static readonly UUID ManagerId = UUID.Parse("00000000-0000-0000-0000-00000000002b");
    static readonly UUID StrangerId = UUID.Parse("00000000-0000-0000-0000-00000000002c");
    static readonly UUID SessionId = UUID.Parse("00000000-0000-0000-0000-000000000002");
    static readonly UUID TransactionId = UUID.Parse("00000000-0000-0000-0000-000000000033");

    /// The pin's cooldown static: `private static double m_lastMapRegenTime`
    /// (LLClientView.cs 11015), shared by every client and region in the
    /// process (11016). The cases set it through this field and read its
    /// class back after each run.
    static readonly FieldInfo LastMapRegenTime =
        typeof(LLClientView).GetField("m_lastMapRegenTime", BindingFlags.NonPublic | BindingFlags.Static)
        ?? throw new InvalidOperationException("m_lastMapRegenTime was not found");

    /// `HandleEstateOwnerMessage` (LLClientView.cs 11017), the private
    /// static the packet job queue runs.
    static readonly MethodInfo Handler =
        typeof(LLClientView).GetMethod("HandleEstateOwnerMessage", BindingFlags.NonPublic | BindingFlags.Static)
        ?? throw new InvalidOperationException("HandleEstateOwnerMessage was not found");

    /// The pin's module registration flag: `protected volatile bool
    /// m_Enabled = false` (WorldMapModule.cs 73). Initialise only raises it
    /// (144 on the resolved key equalling `"WorldMap"`; the subclass
    /// HGWorldMapModule.cs 55-64 on `"HGWorldMap"`), and AddRegion's early
    /// return (158) is the gate that decides whether the estate command's
    /// `RequestModuleInterface<IWorldMapModule>()` (LLClientView.cs 11293)
    /// finds the interface. The field is declared on the base, so this one
    /// FieldInfo reads the inherited flag off both instances.
    static readonly FieldInfo ModuleEnabled =
        typeof(WorldMapModule).GetField("m_Enabled", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("m_Enabled was not found");

    public static int Main(string[] args)
    {
        System.Globalization.CultureInfo.CurrentCulture =
            System.Globalization.CultureInfo.GetCultureInfo("en-US");
        System.Globalization.CultureInfo.CurrentUICulture =
            System.Globalization.CultureInfo.GetCultureInfo("en-US");
        if (args.Length < 2 || (args[0] != "generate" && args[0] != "verify"))
        {
            Console.Error.WriteLine(
                "usage: MapRefreshOracle generate|verify <fixtures/map-refresh> --revision <sha>");
            return 2;
        }
        string action = args[0];
        string directory = Path.GetFullPath(args[1]);
        string revision = args.Length >= 4 && args[2] == "--revision" ? args[3] : "unknown";
        // The test scene's service connectors load plugin dlls by bare name,
        // which LoadFrom resolves from the working directory: this one. The
        // fixture path is absolute by then, so the switch is safe.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);

        var cases = new List<string>
        {
            "# Q740 map-refresh oracle: the pinned HandleEstateOwnerMessage",
            "# refreshmapvisibility case (LLClientView.cs 11290-11316), its shared",
            "# m_lastMapRegenTime static (11015) and the regeneration it calls.",
            "# Fields: agent owner|manager|stranger|nil, module present|absent,",
            "# pre min|max|carried|age=<seconds>, method <hex> (only when the name",
            "# is not the plain one), datagrams, then per alert: id, reliable,",
            "# zerocoded, info (the AlertInfo block count) and text (the Message",
            "# field's hex, the pin's StringToBytes256 output, NUL included);",
            "# regen (GenerateMaptile entries), grid (RegisterRegion calls),",
            "# static (the cooldown's class after the run) and ex (the exception",
            "# the handler threw, innermost type name). Hex is uppercase.",
            $"# pin {revision}",
        };
        World world;
        try
        {
            world = new World();
        }
        catch (Exception error)
        {
            Console.Error.WriteLine($"map-refresh: the fixture scene failed: {error}");
            return 1;
        }
        RunCases(cases, world);
        RunMapkeys(cases);

        string text = string.Join("\n", cases) + "\n";
        string digest = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(text)))
            .ToLowerInvariant();
        Directory.CreateDirectory(directory);
        string casesPath = Path.Combine(directory, "cases.txt");
        string digestPath = Path.Combine(directory, "digest.txt");
        if (action == "generate")
        {
            File.WriteAllText(casesPath, text, new UTF8Encoding(false));
            File.WriteAllText(digestPath, digest + "\n", new UTF8Encoding(false));
            File.WriteAllText(
                Path.Combine(directory, "revision.txt"), revision + "\n", new UTF8Encoding(false));
            Console.WriteLine($"map-refresh: {cases.Count} lines, digest {digest}");
            return 0;
        }
        if (!File.Exists(casesPath) || !File.Exists(digestPath))
        {
            Console.Error.WriteLine($"map-refresh: fixture missing under {directory}");
            return 1;
        }
        string stored = File.ReadAllText(casesPath);
        string storedDigest = File.ReadAllText(digestPath).Trim();
        if (!stored.Equals(text, StringComparison.Ordinal) || storedDigest != digest)
        {
            Console.Error.WriteLine($"map-refresh: fixture differs, expected {digest}");
            string[] expectedLines = text.Split('\n');
            string[] storedLines = stored.Split('\n');
            for (int index = 0; index < Math.Max(expectedLines.Length, storedLines.Length); index++)
            {
                string expectedLine = index < expectedLines.Length ? expectedLines[index] : "<missing>";
                string storedLine = index < storedLines.Length ? storedLines[index] : "<missing>";
                if (!string.Equals(expectedLine, storedLine, StringComparison.Ordinal))
                {
                    Console.Error.WriteLine($"  line {index + 1}:");
                    Console.Error.WriteLine($"    expected: {expectedLine}");
                    Console.Error.WriteLine($"    stored:   {storedLine}");
                    break;
                }
            }
            return 1;
        }
        Console.WriteLine($"map-refresh: {digest} verified");
        return 0;
    }

    /// One case: who issues the command, what the scene holds, what the
    /// cooldown static holds before the run, and the packet's method name
    /// and parameter blocks.
    sealed class CaseSpec
    {
        public required string Name;
        public required UUID Agent;
        public required string AgentLabel;
        public bool Module = true;
        /// `min`, `max`, `carried` (the previous case's leaving) or
        /// `age=<seconds>` (the static set that many seconds behind now).
        public string Pre = "min";
        public string Method = "refreshmapvisibility";
        public string[] Params = Array.Empty<string>();
        public bool ThrowOnGenerate;
        /// Non-null: the grid stub's `RegisterRegion` answers this error
        /// string and the pin throws on it (Scene.cs 6493-6495).
        public string GridError;
    }

    static void RunCases(List<string> cases, World world)
    {
        // The gate (11291): a stranger and the nil uuid are refused before
        // anything else runs, and the refusal is the pin's silent return.
        cases.Add(Run(world, new CaseSpec
        {
            Name = "gate-stranger",
            Agent = StrangerId,
            AgentLabel = "stranger",
        }));
        cases.Add(Run(world, new CaseSpec
        {
            Name = "gate-nil",
            Agent = UUID.Zero,
            AgentLabel = "nil",
        }));
        // The module check (11293-11298): no `IWorldMapModule` registered,
        // the misspelled alert, and the check ahead of the sentinel's.
        cases.Add(Run(world, new CaseSpec
        {
            Name = "module-absent",
            Agent = OwnerId,
            AgentLabel = "owner",
            Module = false,
        }));
        cases.Add(Run(world, new CaseSpec
        {
            Name = "module-absent-behind-sentinel",
            Agent = OwnerId,
            AgentLabel = "owner",
            Module = false,
            Pre = "max",
        }));
        // The sentinel (11299-11303): a regeneration in progress, or an
        // earlier one that threw and left the sentinel up.
        cases.Add(Run(world, new CaseSpec
        {
            Name = "in-progress",
            Agent = OwnerId,
            AgentLabel = "owner",
            Pre = "max",
        }));
        // The two-minute wait (11305-11310): the strict `< 120` against the
        // monotonic seconds, one hair under and one hair over.
        cases.Add(Run(world, new CaseSpec
        {
            Name = "cooldown-60",
            Agent = OwnerId,
            AgentLabel = "owner",
            Pre = "age=60",
        }));
        cases.Add(Run(world, new CaseSpec
        {
            Name = "cooldown-119",
            Agent = OwnerId,
            AgentLabel = "owner",
            Pre = "age=119.5",
        }));
        cases.Add(Run(world, new CaseSpec
        {
            Name = "success-120",
            Agent = OwnerId,
            AgentLabel = "owner",
            Pre = "age=120.5",
        }));
        // The success (11312-11315): the first command of the process
        // regenerates, alerts and stores its own `now`; the command's second
        // inside the wait answers the wait text; and a second client — a
        // second view shell, a second agent, one process — shares the
        // cooldown (11015-11016).
        cases.Add(Run(world, new CaseSpec
        {
            Name = "success-first",
            Agent = OwnerId,
            AgentLabel = "owner",
        }));
        cases.Add(Run(world, new CaseSpec
        {
            Name = "immediate-second",
            Agent = OwnerId,
            AgentLabel = "owner",
            Pre = "carried",
        }));
        cases.Add(Run(world, new CaseSpec
        {
            Name = "second-client",
            Agent = ManagerId,
            AgentLabel = "manager",
            Pre = "carried",
        }));
        // The failure paths: a regeneration that throws leaves the sentinel
        // up (the pin's packet job queue logs the throw and continues, so
        // the next command answers in progress), whether the module's
        // `GenerateMaptile` throws or the grid's `RegisterRegion` answers an
        // error string and `RegenerateMaptileAndReregister` throws on it.
        cases.Add(Run(world, new CaseSpec
        {
            Name = "regen-throws",
            Agent = OwnerId,
            AgentLabel = "owner",
            ThrowOnGenerate = true,
        }));
        cases.Add(Run(world, new CaseSpec
        {
            Name = "regen-throws-then-in-progress",
            Agent = OwnerId,
            AgentLabel = "owner",
            Pre = "carried",
        }));
        cases.Add(Run(world, new CaseSpec
        {
            Name = "grid-error",
            Agent = OwnerId,
            AgentLabel = "owner",
            GridError = "grid refused",
        }));
        // The method name: one trailing NUL drops (Utils.BytesToString), two
        // do not, and the switch compares the decoded string exactly.
        cases.Add(Run(world, new CaseSpec
        {
            Name = "method-nul",
            Agent = OwnerId,
            AgentLabel = "owner",
            Method = "refreshmapvisibility\0",
        }));
        cases.Add(Run(world, new CaseSpec
        {
            Name = "method-nul-nul",
            Agent = OwnerId,
            AgentLabel = "owner",
            Method = "refreshmapvisibility\0\0",
        }));
        cases.Add(Run(world, new CaseSpec
        {
            Name = "method-case",
            Agent = OwnerId,
            AgentLabel = "owner",
            Method = "RefreshMapVisibility",
        }));
        // The parameter blocks: the case reads none, so none and many both
        // run the command.
        cases.Add(Run(world, new CaseSpec
        {
            Name = "no-params",
            Agent = OwnerId,
            AgentLabel = "owner",
        }));
        cases.Add(Run(world, new CaseSpec
        {
            Name = "extra-params",
            Agent = OwnerId,
            AgentLabel = "owner",
            Params = new[] { "one", "two", "three" },
        }));
    }

    /// The map module key's rows: the pin's own two module classes — the
    /// stock plugin registration loads both (PluginRegistration.cs 157/159) —
    /// each `Initialise`d over a Nini config built here, with the two
    /// instances' `m_Enabled` recorded after. The estate command's
    /// `RequestModuleInterface<IWorldMapModule>()` finds whichever raised it
    /// through `AddRegion` (WorldMapModule.cs 156-181, the inherited
    /// HGWorldMapModule.cs 83-88), and the Ferroan config flag resolves the
    /// same key the same way and enables on either word:
    /// `crates/ferroan-region/src/config.rs`'s `world_map_module` replays
    /// these rows instead of restating the mapping.
    ///
    /// `map`/`startup` are the `WorldMapModule` key's value in each section,
    /// `-` where the key is absent. `GetConfigVarFromSections` visits Map
    /// then Startup, the latter overwriting any value found before it, an
    /// explicitly empty one included (Util.cs 2154-2173); the resolved key
    /// enables the base on `"WorldMap"` — the key's own default, so an absent
    /// key registers the module — and the subclass on `"HGWorldMap"`, the
    /// comparison the pin's string `==`: exact and case-sensitive.
    static void RunMapkeys(List<string> cases)
    {
        cases.Add("# The map module key's rows: the pin's own WorldMapModule");
        cases.Add("# (WorldMapModule.cs 138-153) and HGWorldMapModule");
        cases.Add("# (HGWorldMapModule.cs 55-64), each Initialised over the");
        cases.Add("# Nini config built here. map/startup: the key's value in");
        cases.Add("# each section, '-' absent. startup-other: a key the");
        cases.Add("# [Startup] section carries while WorldMapModule stays");
        cases.Add("# absent - the layered RegionServer.ini shape, the section");
        cases.Add("# present without the key. base/hg: the two instances'");
        cases.Add("# m_Enabled after Initialise.");
        foreach ((string name, string map, string startup, string other) in new[]
        {
            ("absent", "-", "-", null),
            ("map-names", "WorldMap", "-", null),
            ("map-hg", "HGWorldMap", "-", null),
            ("map-empty", "", "-", null),
            ("map-none", "None", "-", null),
            ("map-lowercase", "worldmap", "-", null),
            ("startup-names", "-", "WorldMap", null),
            ("startup-hg", "-", "HGWorldMap", null),
            ("startup-over-map", "WorldMap", "HGWorldMap", null),
            ("startup-over-map-reversed", "HGWorldMap", "WorldMap", null),
            ("startup-empty-over-map", "WorldMap", "", null),
            // The layered-ini shape: a [Startup] section present without
            // the key. GetConfigVarFromSections reads each visited section
            // with the value resolved so far as its default (Util.cs
            // 2154-2173), so the section's presence alone changes nothing:
            // [Map]'s value stands, and with no [Map] key the original
            // default "WorldMap" stands.
            ("startup-present-map-none", "None", "-", "FrameTime=0.0909"),
            ("startup-present-no-map", "-", "-", "FrameTime=0.0909"),
        })
        {
            var config = new StringBuilder();
            if (map != "-")
            {
                config.Append("[Map]\nWorldMapModule=").Append(map).Append('\n');
            }
            if (startup != "-" || other != null)
            {
                config.Append("[Startup]");
                if (startup != "-")
                {
                    config.Append("\nWorldMapModule=").Append(startup);
                }
                if (other != null)
                {
                    config.Append('\n').Append(other);
                }
                config.Append('\n');
            }
            var source = new IniConfigSource(new StringReader(config.ToString()));
            var module = new WorldMapModule();
            var hg = new HGWorldMapModule();
            module.Initialise(source);
            hg.Initialise(source);
            cases.Add(
                $"mapkey {name} map={map} startup={startup}"
                + (other != null ? $" startup-other={other}" : "")
                + $" -> base={Flag(ModuleEnabled.GetValue(module))}"
                + $" hg={Flag(ModuleEnabled.GetValue(hg))}");
        }
    }

    /// A recorded flag in the fixture's lowercase spelling.
    static string Flag(object value) => value is true ? "true" : "false";

    /// One case: set the static, reset the stand-ins, fire the handler
    /// through the view's own circuit and record what the pin answered.
    static string Run(World world, CaseSpec spec)
    {
        switch (spec.Pre)
        {
            case "min":
                LastMapRegenTime.SetValue(null, double.MinValue);
                break;
            case "max":
                LastMapRegenTime.SetValue(null, double.MaxValue);
                break;
            case "carried":
                break;
            default:
                double age = double.Parse(
                    spec.Pre["age=".Length..], System.Globalization.CultureInfo.InvariantCulture);
                LastMapRegenTime.SetValue(null, Util.GetTimeStamp() - age);
                break;
        }
        world.SetMapModule(spec.Module);
        world.Map.Reset(spec.ThrowOnGenerate);
        world.Grid.Reset(spec.GridError);

        using var harness = new ViewHarness(world.Scene, spec.Agent);
        var packet = new EstateOwnerMessagePacket();
        packet.AgentData = new EstateOwnerMessagePacket.AgentDataBlock();
        packet.AgentData.AgentID = spec.Agent;
        packet.AgentData.SessionID = SessionId;
        packet.AgentData.TransactionID = TransactionId;
        packet.MethodData = new EstateOwnerMessagePacket.MethodDataBlock();
        packet.MethodData.Method = Encoding.UTF8.GetBytes(spec.Method);
        packet.MethodData.Invoice = TransactionId;
        packet.ParamList = spec.Params
            .Select(parameter => new EstateOwnerMessagePacket.ParamListBlock
            {
                Parameter = Encoding.UTF8.GetBytes(parameter),
            })
            .ToArray();

        string thrown = "none";
        try
        {
            Handler.Invoke(null, new object[] { harness.View, packet });
        }
        catch (TargetInvocationException invocation)
        {
            // The pin's packet job queue logs the throw and continues
            // (JobEngine.cs 246-250); the oracle records the innermost type
            // the handler let escape.
            thrown = (invocation.InnerException ?? invocation).GetType().Name;
        }
        harness.Flush();

        var datagrams = new List<byte[]>();
        while (datagrams.Count < 4)
        {
            byte[] got = harness.TryReceiveOne(250);
            if (got == null)
                break;
            datagrams.Add(got);
        }

        var line = new StringBuilder();
        line.Append("case ").Append(spec.Name)
            .Append(" agent=").Append(spec.AgentLabel)
            .Append(" module=").Append(spec.Module ? "present" : "absent")
            .Append(" pre=").Append(spec.Pre);
        if (spec.Method != "refreshmapvisibility")
            line.Append(" method=").Append(Convert.ToHexString(Encoding.UTF8.GetBytes(spec.Method)));
        line.Append(" -> datagrams=").Append(datagrams.Count);
        if (datagrams.Count > 0)
        {
            var alert = (AlertMessagePacket)Decode(datagrams[0]);
            line.Append(" id=").Append(alert.Header.ID)
                .Append(" reliable=").Append(alert.Header.Reliable ? "true" : "false")
                .Append(" zerocoded=").Append(alert.Header.Zerocoded ? "true" : "false")
                .Append(" info=").Append(alert.AlertInfo == null ? 0 : alert.AlertInfo.Length)
                .Append(" text=").Append(Hex(alert.AlertData.Message));
        }
        line.Append(" regen=").Append(world.Map.Calls)
            .Append(" grid=").Append(world.Grid.RegisterCalls)
            .Append(" static=").Append(StaticClass((double)LastMapRegenTime.GetValue(null)))
            .Append(" ex=").Append(thrown);
        return line.ToString();
    }

    /// The static's class after a run: the pin's two sentinels or a finite
    /// timestamp. The recording never carries the timestamp itself.
    static string StaticClass(double value) =>
        value == double.MinValue ? "min"
        : value == double.MaxValue ? "max"
        : "finite";

    static string Hex(byte[] bytes) =>
        bytes == null || bytes.Length == 0 ? "-" : Convert.ToHexString(bytes);

    /// `Packet.BuildPacket`, the call `LLUDPServer` makes for every packet
    /// it reads.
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

    static object Get(object target, string name)
    {
        FieldInfo field = target.GetType().GetField(
            name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
        if (field == null)
            throw new InvalidOperationException(name + " was not found");
        return field.GetValue(target);
    }

    static void SetMember(object target, string name, object value)
    {
        for (Type cursor = target.GetType(); cursor != null; cursor = cursor.BaseType)
        {
            FieldInfo field = cursor.GetField(
                name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (field != null)
            {
                field.SetValue(target, value);
                return;
            }
        }
        throw new InvalidOperationException(name + " was not found");
    }

    /// Rewinds a bucket's first-drip skip so the next drip fills it.
    static void Prime(TokenBucket bucket)
    {
        SetMember(bucket, "m_lastDrip", Util.GetTimeStamp() - 1.0);
    }

    /// One region: the pin's real scene over its own test harness, the real
    /// permissions module behind the estate gate, and the two recording
    /// stand-ins for the interfaces the case reaches — the world map module
    /// whose `GenerateMaptile` the regeneration calls, and the grid service
    /// whose `RegisterRegion` the regeneration re-registers through.
    sealed class World
    {
        public Scene Scene { get; }
        public RecordingWorldMap Map { get; }
        public RecordingGrid Grid { get; }

        public World()
        {
            var helpers = new SceneHelpers();
            Scene = helpers.SetupScene("MapRefreshFixture", RegionId, 1000, 1000);
            Scene.RegionInfo.EstateSettings.EstateOwner = OwnerId;
            Scene.RegionInfo.EstateSettings.EstateManagers = new[] { ManagerId };

            var permissions = new DefaultPermissionsModule();
            permissions.Initialise(new IniConfigSource());
            permissions.AddRegion(Scene);
            if (Scene.RequestModuleInterface<IPermissionsModule>() is not DefaultPermissionsModule)
                throw new InvalidOperationException("DefaultPermissionsModule did not register");

            Map = new RecordingWorldMap();
            Grid = new RecordingGrid();
            // The scene's grid service is the pin's own connector, cached in
            // `m_GridService` during SetupScene's own registration; the
            // case's regeneration re-registers through the `GridService`
            // property, so the cached field is swapped for the recording
            // stub before any case runs.
            SetMember(Scene, "m_GridService", Grid);
            // The module registers per case: `AddRegion`'s enabled branch is
            // what puts `IWorldMapModule` on the scene (WorldMapModule.cs
            // 171), and the case's lookup answers the registration.
            SetMapModule(true);
        }

        public void SetMapModule(bool registered)
        {
            if (registered)
                Scene.RegisterModuleInterface<IWorldMapModule>(Map);
            else
                Scene.UnregisterModuleInterface<IWorldMapModule>(Map);
            bool found = Scene.RequestModuleInterface<IWorldMapModule>() != null;
            if (found != registered)
                throw new InvalidOperationException("the world map stub registration did not take");
        }
    }

    /// The pin's `IWorldMapModule` stand-in. The interface has two members
    /// (`GenerateMaptile`, `MapBlockFromGridRegion`); the regeneration path
    /// reaches the first, and its entry count is the readout of "the
    /// regeneration ran". The throw switch drives the failure the pin's
    /// exception path leaves the sentinel up for.
    sealed class RecordingWorldMap : IWorldMapModule
    {
        public int Calls;
        public bool Throw;

        public void Reset(bool throwOnGenerate)
        {
            Calls = 0;
            Throw = throwOnGenerate;
        }

        public void GenerateMaptile()
        {
            Calls++;
            if (Throw)
                throw new InvalidOperationException("the tile generation failed");
        }

        public void MapBlockFromGridRegion(MapBlockData block, GridRegion r, uint flag)
        {
        }
    }

    /// The pin's `IGridService` stand-in: `RegenerateMaptileAndReregister`
    /// calls `RegisterRegion` (Scene.cs 6493) and throws on a non-empty
    /// error string (6494-6495). Every other member is outside this path
    /// and refuses, so a case that reaches one fails loudly.
    sealed class RecordingGrid : IGridService
    {
        public int RegisterCalls;
        public string Error;

        public void Reset(string error)
        {
            RegisterCalls = 0;
            Error = error;
        }

        public string RegisterRegion(UUID scopeID, GridRegion regionInfos)
        {
            RegisterCalls++;
            return Error ?? string.Empty;
        }

        public bool DeregisterRegion(UUID regionID) => throw new NotSupportedException();
        public List<GridRegion> GetNeighbours(UUID scopeID, UUID regionID) => throw new NotSupportedException();
        public GridRegion GetRegionByUUID(UUID scopeID, UUID regionID) => throw new NotSupportedException();
        public GridRegion GetRegionByHandle(UUID scopeID, ulong regionhandle) => throw new NotSupportedException();
        public GridRegion GetRegionByPosition(UUID scopeID, int x, int y) => throw new NotSupportedException();
        public GridRegion GetRegionByName(UUID scopeID, string regionName) => throw new NotSupportedException();
        public GridRegion GetRegionByURI(UUID scopeID, RegionURI uri) => throw new NotSupportedException();
        public GridRegion GetLocalRegionByName(UUID scopeID, string regionName) => throw new NotSupportedException();
        public GridRegion GetLocalRegionByURI(UUID scopeID, RegionURI uri) => throw new NotSupportedException();
        public List<GridRegion> GetRegionsByName(UUID scopeID, string name, int maxNumber) => throw new NotSupportedException();
        public List<GridRegion> GetRegionsByURI(UUID scopeID, RegionURI uri, int maxNumber) => throw new NotSupportedException();
        public List<GridRegion> GetRegionRange(UUID scopeID, int xmin, int xmax, int ymin, int ymax) => throw new NotSupportedException();
        public List<GridRegion> GetDefaultRegions(UUID scopeID) => throw new NotSupportedException();
        public List<GridRegion> GetDefaultHypergridRegions(UUID scopeID) => throw new NotSupportedException();
        public List<GridRegion> GetFallbackRegions(UUID scopeID, int x, int y) => throw new NotSupportedException();
        public List<GridRegion> GetHyperlinks(UUID scopeID) => throw new NotSupportedException();
        public List<GridRegion> GetOnlineRegions(UUID scopeID, int x, int y, int maxCount) => throw new NotSupportedException();
        public int GetRegionFlags(UUID scopeID, UUID regionID) => throw new NotSupportedException();
        public Dictionary<string, object> GetExtraFeatures() => throw new NotSupportedException();
    }

    /// One case's socket, server shell, client at sequence 1 and view shell,
    /// as the money oracle's harness builds it: an uninitialized `LLUDPServer`
    /// over a bound socket, a real `LLUDPClient` with the stock throttle
    /// rates, and an uninitialized `LLClientView` carrying the ids and the
    /// real scene. The packet classes, the serializers, the throttle and the
    /// send path are the pin's own, so the datagram on the socket is what
    /// `SendAlertMessage` (3186-3193) writes.
    sealed class ViewHarness : IDisposable
    {
        public UdpClient Listener { get; }
        public LLUDPClient Client { get; }
        public LLClientView View { get; }

        readonly Socket ServerSocket;

        public ViewHarness(Scene scene, UUID agent)
        {
            Listener = new UdpClient(new IPEndPoint(IPAddress.Loopback, 0));
            IPEndPoint remote = (IPEndPoint)Listener.Client.LocalEndPoint;
            ServerSocket = new Socket(AddressFamily.InterNetwork, SocketType.Dgram, ProtocolType.Udp);
            ServerSocket.Bind(new IPEndPoint(IPAddress.Loopback, 0));
            LLUDPServer server = (LLUDPServer)RuntimeHelpers.GetUninitializedObject(typeof(LLUDPServer));
            SetMember(server, "m_udpSocket", ServerSocket);
            ThrottleRates rates = new ThrottleRates(new IniConfigSource(new StringReader("")));
            TokenBucket parent = new TokenBucket(null, rates.Total, rates.Total);
            Client = new LLUDPClient(server, rates, parent, 1, UUID.Zero, remote, 0, 0);
            if (!Client.IsConnected)
                throw new InvalidOperationException("client is not connected");
            // A fresh bucket starts empty and skips its first drip for 1000
            // clock seconds (`TokenBucket.cs` 184), so `RemoveTokens` finds
            // no tokens and the Task outbox would hold the capture forever.
            // Rewinding `m_lastDrip` over the whole chain lets the first drip
            // fill every bucket to its burst; the capture needs the send path
            // only, and each bucket's burst (Task 185 bytes) covers a packet.
            Prime(parent);
            TokenBucket adaptive = (TokenBucket)Get(Client, "m_throttleClient");
            Prime(adaptive);
            foreach (TokenBucket bucket in (Array)Get(Client, "m_throttleCategories"))
                Prime(bucket);
            // LLClientView's real constructor subscribes HandleHasUpdates and
            // HandleQueueEmpty (543-544); this shell skips it, and an empty
            // queue would otherwise fire the null event.
            Client.HasUpdates += _ => false;
            Client.OnQueueEmpty += _ => { };
            View = (LLClientView)RuntimeHelpers.GetUninitializedObject(typeof(LLClientView));
            SetMember(View, "m_udpServer", server);
            SetMember(View, "m_udpClient", Client);
            SetMember(View, "m_agentId", agent);
            SetMember(View, "m_sessionId", SessionId);
            SetMember(View, "m_scene", scene);
        }

        /// Drains the client's outboxes the way `LLUDPServer`'s send loop
        /// does: `DequeueOutgoing` sends what the throttle buckets hold
        /// tokens for, until the queues run dry.
        public void Flush()
        {
            for (int i = 0; i < 64 && Client.DequeueOutgoing(); i++)
            {
            }
        }

        /// One datagram, or null when the socket stays quiet.
        public byte[] TryReceiveOne(int milliseconds)
        {
            Listener.Client.ReceiveTimeout = milliseconds;
            IPEndPoint from = new IPEndPoint(IPAddress.Any, 0);
            try
            {
                return Listener.Receive(ref from);
            }
            catch (SocketException)
            {
                return null;
            }
        }

        public void Dispose()
        {
            Listener.Dispose();
            ServerSocket.Dispose();
        }
    }
}