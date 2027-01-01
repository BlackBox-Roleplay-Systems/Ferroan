// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q616 (P5.13): region-info write observations from the pinned estate module,
// permissions gate, parser sniff and the client-stack parameter helpers. The
// row names these C# sites; every observation here runs the pin's own code.
//
// Q621 (P5.18a) adds the `terrain260` group: the pinned
// EstateManagementModule.SetEstateTerrainBaseTexture (635-683) and
// SetEstateTerrainTextureHeights (686-712) on a fresh RegionSettings per case
// with a viewer whose ViewerFlags the oracle sets through the real property,
// and the conversions the (260) texturedetail and textureheights walks run
// (LLClientView.cs 11056-11091): string.Split(' '), Convert.ToInt16,
// Convert.ToSingle under the en-US NumberFormatInfo and new UUID(string).
//
// Q622 (P5.18b) adds the `water260` group: the pinned
// EstateManagementModule.SetRegionTerrainSettings (720-755) and
// ChangeWaterHeight (2313-2325) on a fresh RegionSettings per case, with a
// recording PhysicsScene subclass so the SetWaterLevel gate at 747 is
// observable, and the two tail events subscribed so the order 753-755 leaves
// is recorded. The conversions its nine parameters run are the `terrain260
// single` and `param260` rows: the same Convert.ToSingle under the same
// Culture.NumberFormatInfo and the same private convertParamStringToBool.
//
// The observations run the pin's own code: EstateManagementModule's
// SetRegionInfobyCap (571-631) and its private EstateSetRegionInfoHandler
// (540-568) through reflection, DefaultPermissionsModule's
// CanIssueEstateCommand through Scene.Permissions, the OSD coercion methods
// on the assemblies the pin links (UtopiaSkye.OpenMetaverse.StructuredData
// 1.2.9, which the pin's Directory.Build.props references), and
// OSDParser.Deserialize's header sniff. The scene comes from the pin's own
// test harness (SceneHelpers.SetupScene), with a fresh RegionSettings before
// every case so each observation starts from the C# initialisers.
//
// Q796 writes one file per group: fixtures/region-write/cases/<group>.txt
// with its own digest at fixtures/region-write/digests/<group>.txt, and
// revision.txt beside them. The single cases.txt and digest.txt this oracle
// wrote are gone, so two rows adding cases to different groups write nothing
// in common. verify recomputes every group and compares each file byte for
// byte, each digest, the pairing of the two folders and the pin. The culture
// is pinned to en-US: the pin's String coercions parse under the current
// culture, and Ferroan always parses en-US (docs/found/Q616.md).

using System.Globalization;
using System.Net;
using System.Net.Sockets;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Security.Cryptography;
using System.Text;
using Nini.Config;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenMetaverse.StructuredData;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.World.Estate;
using OpenSim.Region.CoreModules.World.Permissions;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
// The scene commands module the estate debug request reaches
// (EstateManagementModule.cs 1646-1656). The pin declares it under the
// attachments namespace — Source/OpenSim.Region.OptionalModules/World/SceneCommands/SceneCommandsModule.cs
// opens `namespace OpenSim.Region.OptionalModules.Avatar.Attachments` at line
// 36, and PluginRegistration.cs 75 registers that fully-qualified name — so
// the using below is the one that declares `SceneCommandsModule`, and the
// path is not. The csproj references the pin's project; nothing is copied.
using OpenSim.Region.OptionalModules.Avatar.Attachments;
using OpenSim.Region.PhysicsModules.SharedBase;
using OpenSim.Tests.Common;
using RegionInfo = OpenSim.Framework.RegionInfo;
using TokenBucket = OpenSim.Region.ClientStack.LindenUDP.TokenBucket;

// Q716 (P5.13f) puts the estate flag write's two groups in EstateChange.cs,
// which is the same class as a second part: the recording's helpers and the
// fixture scene live here, and the write's own rows live beside the pin's
// handlers they measure.
public static partial class Program
{
    static readonly UUID RegionId = UUID.Parse("00000000-0000-0000-0000-000000000074");
    static readonly UUID OwnerId = UUID.Parse("00000000-0000-0000-0000-00000000002a");
    static readonly UUID ManagerId = UUID.Parse("00000000-0000-0000-0000-00000000002b");
    static readonly UUID StrangerId = UUID.Parse("00000000-0000-0000-0000-00000000002c");
    static readonly UUID SomeUuid = UUID.Parse("00000000-0000-0000-0000-000000000001");
    // The three scenes the estate debug request's cases run on (Q741): one per
    // commands-module state, because a scene cannot unregister a module
    // interface.
    static readonly UUID DebugAbsentRegion = UUID.Parse("00000000-0000-0000-0000-000000000075");
    static readonly UUID DebugCommandsRegion = UUID.Parse("00000000-0000-0000-0000-000000000076");
    static readonly UUID DebugOptionsRegion = UUID.Parse("00000000-0000-0000-0000-000000000077");

    /// One region, the real estate module under test and the real permissions
    /// module behind the gate. The estate module registers before any case
    /// runs; the scene's clients are none, so the fan-out and the save event
    /// the two write methods end with are the no-ops they are on a region no
    /// viewer has joined.
    sealed class World
    {
        public Scene Scene { get; }
        public EstateManagementModule Estate { get; }

        public World()
        {
            var helpers = new SceneHelpers();
            Scene = helpers.SetupScene("WriteFixture", RegionId, 1000, 1000);
            // The clamp's upper bound, the same 100 the Rust tables use.
            Scene.RegionInfo.AgentCapacity = 100;
            Scene.RegionInfo.EstateSettings.EstateOwner = OwnerId;
            Scene.RegionInfo.EstateSettings.EstateManagers = new[] { ManagerId };

            var permissions = new DefaultPermissionsModule();
            permissions.Initialise(new IniConfigSource());
            permissions.AddRegion(Scene);
            if (Scene.RequestModuleInterface<IPermissionsModule>() is not DefaultPermissionsModule)
                throw new InvalidOperationException("DefaultPermissionsModule did not register");

            var estate = new EstateManagementModule();
            estate.Initialise(new IniConfigSource());
            estate.AddRegion(Scene);
            if (Scene.RequestModuleInterface<IEstateModule>() is not EstateManagementModule)
                throw new InvalidOperationException("EstateManagementModule did not register");
            Estate = estate;
        }
    }

    /// A viewer that records the one call `HandleRegionInfoRequest` makes.
    /// `IClientAPI` declares well over a hundred members and the handler ends
    /// with a single call — `remote_client.SendRegionInfoToEstateMenu(args)`
    /// (`EstateManagementModule.cs` 1919) — so a dispatch proxy stands in for
    /// the client and keeps the args the pin's own module built. `Other` names
    /// any member the handler reaches besides that one, which stays `-` on
    /// every row: the read touches nothing else on the client.
    ///
    /// Not sealed. `DispatchProxy.Create` generates a type that subclasses
    /// this one at runtime, so a sealed base compiles and then throws
    /// `ArgumentException` at the first `Create` call.
    public class RegionInfoCapture : DispatchProxy
    {
        public RegionInfoForEstateMenuArgs Args;
        public int Calls;
        public string Other;

        protected override object Invoke(MethodInfo targetMethod, object[] args)
        {
            if (targetMethod.Name == "SendRegionInfoToEstateMenu")
            {
                Calls++;
                Args = (RegionInfoForEstateMenuArgs)args[0];
                return null;
            }
            Other ??= targetMethod.Name;
            return null;
        }
    }

    /// One scene with the real estate module and an optional
    /// `ISceneCommandsModule`, for the estate debug request's cases (Q741).
    /// `SceneBase` keeps no removal for `ModuleInterfaces`, so a scene that
    /// registered a commands module keeps one: each state gets its own scene.
    /// The pin's own module goes in through `AddRegion` (`SceneCommandsModule.cs`
    /// 66-73), which stores the scene its `SetSceneDebugOptions` reads; the
    /// recording stand-in registers the interface directly.
    sealed class DebugScene
    {
        public Scene Scene { get; }
        public EstateManagementModule Estate { get; }

        public DebugScene(string name, UUID regionId, ISceneCommandsModule commands)
        {
            var helpers = new SceneHelpers();
            Scene = helpers.SetupScene(name, regionId, 1000, 1000);
            var estate = new EstateManagementModule();
            estate.Initialise(new IniConfigSource());
            estate.AddRegion(Scene);
            if (Scene.RequestModuleInterface<IEstateModule>() is not EstateManagementModule)
                throw new InvalidOperationException("EstateManagementModule did not register");
            if (commands is null)
            {
                if (Scene.RequestModuleInterface<ISceneCommandsModule>() is not null)
                    throw new InvalidOperationException("the scene started with a commands module");
            }
            else if (commands is SceneCommandsModule real)
            {
                // The pin's own module: AddRegion is what stores m_scene, which
                // SetSceneDebugOptions reads, so registering the interface
                // alone would leave it null.
                real.AddRegion(Scene);
                if (Scene.RequestModuleInterface<ISceneCommandsModule>() is not SceneCommandsModule)
                    throw new InvalidOperationException("SceneCommandsModule did not register");
            }
            else
            {
                Scene.RegisterModuleInterface(commands);
                if (!ReferenceEquals(Scene.RequestModuleInterface<ISceneCommandsModule>(), commands))
                    throw new InvalidOperationException("the commands module did not register");
            }
            Estate = estate;
        }
    }

    /// Records the options dictionary the estate handler hands the commands
    /// module (Q741), so the keys, their order and the `(!x).ToString()`
    /// spelling are the recording's and not a reading of the source. It moves
    /// nothing: the effects of the pin's own `SetSceneDebugOptions` are the
    /// `SceneCommandsModule` cases'.
    sealed class RecordingCommands : ISceneCommandsModule
    {
        public List<string> Calls { get; } = new();

        public void SetSceneDebugOptions(Dictionary<string, string> options)
        {
            Calls.Add(string.Join(",", options.Select(pair => $"{pair.Key}={pair.Value}")));
        }
    }

    public static int Main(string[] args)
    {
        CultureInfo.CurrentCulture = new CultureInfo("en-US");
        CultureInfo.CurrentUICulture = new CultureInfo("en-US");
        if (args.Length < 2 || (args[0] != "generate" && args[0] != "verify"))
        {
            Console.Error.WriteLine(
                "usage: RegionWriteOracle generate|verify <fixtures/region-write> --revision <sha>");
            return 2;
        }
        string action = args[0];
        string directory = Path.GetFullPath(args[1]);
        string revision = args.Length >= 4 && args[2] == "--revision" ? args[3] : "unknown";
        // The test scene's service connectors load plugin dlls by bare name,
        // which LoadFrom resolves from the working directory: this one. The
        // fixture path is absolute by then, so the switch is safe.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);

        World world;
        try
        {
            world = new World();
        }
        catch (Exception error)
        {
            Console.Error.WriteLine($"region-write: the fixture scene failed: {error}");
            return 1;
        }

        // Q796: one group, one file. The groups keep the order they were
        // emitted in while the recording was one file, so concatenating their
        // rows reproduces the `cases.txt` this replaced line for line; what
        // changes is that two rows adding cases to different groups now write
        // different files and different digests.
        var coerce = new CaseGroup("coerce");
        CoerceCases(coerce.Rows);
        var unicode = new CaseGroup("unicode");
        UnicodeCases(unicode.Rows);
        var convert260 = new CaseGroup("convert260");
        Convert260Cases(convert260.Rows);
        var param260 = new CaseGroup("param260");
        Param260Cases(param260.Rows);
        var cap = new CaseGroup("cap");
        CapCases(cap.Rows, world);
        var handler = new CaseGroup("handler");
        HandlerCases(handler.Rows, world);
        var gate = new CaseGroup("gate");
        GateCases(gate.Rows, world);
        // Q724: the covenant groups sit where the single-file recording
        // emitted them, between gate and flags.
        var covenant260 = new CaseGroup("covenant260");
        var covenantreply = new CaseGroup("covenantreply");
        CovenantCases(covenant260, covenantreply, world);
        var flags = new CaseGroup("flags");
        FlagsCases(flags.Rows, world);
        var terrain260 = new CaseGroup("terrain260");
        TerrainCases(terrain260.Rows, world);
        TerrainConvertCases(terrain260.Rows);
        var debug = new CaseGroup("debug");
        DebugCases(debug.Rows);
        var sniff = new CaseGroup("sniff");
        SniffCases(sniff.Rows);
        var request = new CaseGroup("request");
        RequestCases(request.Rows, world);

        // Q715 (P5.13c) appends its three groups after the rows above, so
        // Q616's rows keep the positions and the line numbers this fixture's
        // comments cite and `water260` stays last.
        var floater = new CaseGroup("floater");
        FloaterCases(floater.Rows, world);
        // The estate flags word `estateupdateinfo`'s parameter 3 carries. It is
        // `GetEstateFlags` (2360-2394), which is not `GetRegionFlags`
        // (134-191) the `RegionInfo` packet sends: the two read different
        // fields and set different bits.
        var estateflags = new CaseGroup("estateflags");
        EstateFlagsCases(estateflags.Rows, world);
        // `Utils.StringToBytes`, the one-argument overload both text parameters
        // ride (6710, 6720), measured on the pin's own assembly.
        var stringtobytes = new CaseGroup("stringtobytes");
        StringToBytesCases(stringtobytes.Rows);

        // Last but one, so the group is a pure addition to the recording: every
        // row the groups above it write keeps its place in the concatenation.
        var water260 = new CaseGroup("water260");
        WaterCases(water260.Rows, world);

        // Q727 (P5.18c) appends the estate console's five commands after every
        // group above, so this is a pure addition to the recording too.
        var console = new CaseGroup("console");
        ConsoleCases(console.Rows, world);

        // Q716 (P5.13f) appends the estate flag write's two handlers after every
        // group above, on the same fixture scene and in this order: the UDP
        // handler installs the recording stand-ins the cap handler reuses, and
        // the cap handler registers the cap module on the scene the UDP handler
        // already ran on. Both are pure additions to the recording.
        var estatechange = new CaseGroup("estatechange");
        EstateChangeCases(estatechange.Rows, world);
        var estatechangecap = new CaseGroup("estatechangecap");
        EstateChangeCapCases(estatechangecap.Rows);

        CaseGroup[] groups =
        {
            coerce, unicode, convert260, param260, cap, handler, gate,
            covenant260, covenantreply, flags, terrain260, debug, sniff,
            request, floater, estateflags, stringtobytes, water260, console,
            estatechange, estatechangecap,
        };
        foreach (CaseGroup group in groups)
        {
            // A group that recorded nothing means its call stopped adding
            // rows, which the single-file recording would have hidden inside
            // the next group's block.
            if (group.Rows.Count == 0)
            {
                Console.Error.WriteLine($"region-write: the {group.Name} group recorded no rows");
                return 1;
            }
        }

        // Every group file carries the same three header lines: the
        // recording's title, its culture and the pin the run is at.
        List<string> header = new()
        {
            "# Q616 region-write oracle: the pinned estate module, permissions gate,",
            "# OSD coercions and parser sniff. en-US culture pinned.",
            $"# pin {revision}",
        };
        var files = new List<CaseFile>(groups.Length);
        foreach (CaseGroup group in groups)
        {
            string text = string.Join("\n", header.Concat(group.Rows)) + "\n";
            string digest = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(text)))
                .ToLowerInvariant();
            files.Add(new CaseFile(group, text, digest));
        }

        string casesDirectory = Path.Combine(directory, "cases");
        string digestsDirectory = Path.Combine(directory, "digests");
        if (action == "generate")
        {
            Directory.CreateDirectory(casesDirectory);
            Directory.CreateDirectory(digestsDirectory);
            int rows = 0;
            foreach (CaseFile file in files)
            {
                File.WriteAllText(
                    Path.Combine(casesDirectory, file.Group.Name + ".txt"),
                    file.Text,
                    new UTF8Encoding(false));
                File.WriteAllText(
                    Path.Combine(digestsDirectory, file.Group.Name + ".txt"),
                    file.Digest + "\n",
                    new UTF8Encoding(false));
                Console.WriteLine(
                    $"region-write: cases/{file.Group.Name}.txt {file.Group.Rows.Count} rows {file.Digest}");
                rows += file.Group.Rows.Count;
            }
            File.WriteAllText(
                Path.Combine(directory, "revision.txt"), revision + "\n", new UTF8Encoding(false));
            Console.WriteLine($"region-write: {files.Count} groups, {rows} rows written");
            return 0;
        }

        // The single-file recording Q796 removed must not sit beside the
        // per-group folders: an old citation would point a reader at it and
        // nothing would check its bytes.
        foreach (string stale in new[] { "cases.txt", "digest.txt" })
        {
            if (File.Exists(Path.Combine(directory, stale)))
            {
                Console.Error.WriteLine(
                    $"region-write: {stale} is the pre-Q796 single-file recording; remove it and regenerate");
                return 1;
            }
        }

        string revisionPath = Path.Combine(directory, "revision.txt");
        if (!File.Exists(revisionPath))
        {
            Console.Error.WriteLine($"region-write: fixture missing under {directory}");
            return 1;
        }
        string storedRevision = File.ReadAllText(revisionPath).Trim();
        if (!string.Equals(storedRevision, revision, StringComparison.Ordinal))
        {
            Console.Error.WriteLine(
                $"region-write: revision.txt records {storedRevision}, not the pin {revision}");
            return 1;
        }

        HashSet<string> expected = new(
            files.Select(file => file.Group.Name + ".txt"), StringComparer.Ordinal);
        foreach (string stray in Strays(casesDirectory, expected))
        {
            Console.Error.WriteLine(
                $"region-write: cases/{stray} is not a group this run recorded; remove it or add the group");
            return 1;
        }
        foreach (string stray in Strays(digestsDirectory, expected))
        {
            Console.Error.WriteLine(
                $"region-write: digests/{stray} is not a group this run recorded; remove it or add the group");
            return 1;
        }

        int verified = 0;
        foreach (CaseFile file in files)
        {
            string casesPath = Path.Combine(casesDirectory, file.Group.Name + ".txt");
            string digestPath = Path.Combine(digestsDirectory, file.Group.Name + ".txt");
            if (!File.Exists(casesPath) || !File.Exists(digestPath))
            {
                Console.Error.WriteLine(
                    $"region-write: cases/{file.Group.Name}.txt or digests/{file.Group.Name}.txt is missing under {directory}");
                return 1;
            }
            string stored = File.ReadAllText(casesPath);
            string storedDigest = File.ReadAllText(digestPath).Trim();
            if (!stored.Equals(file.Text, StringComparison.Ordinal)
                || !string.Equals(storedDigest, file.Digest, StringComparison.Ordinal))
            {
                Console.Error.WriteLine(
                    $"region-write: cases/{file.Group.Name}.txt differs, expected {file.Digest}");
                string[] expectedLines = file.Text.Split('\n');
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
            verified += file.Group.Rows.Count;
        }
        Console.WriteLine($"region-write: {files.Count} groups, {verified} rows verified");
        return 0;
    }

    /// One group's rows, in the order the oracle emits them (Q796). The
    /// recording is one file per group, so a group is the unit two pull
    /// requests stop sharing.
    sealed class CaseGroup
    {
        public CaseGroup(string name)
        {
            Name = name;
        }

        public string Name { get; }

        public List<string> Rows { get; } = new();
    }

    /// One group's recomputed file text and its SHA-256, the two things
    /// `verify` compares against the committed pair.
    sealed class CaseFile
    {
        public CaseFile(CaseGroup group, string text, string digest)
        {
            Group = group;
            Text = text;
            Digest = digest;
        }

        public CaseGroup Group { get; }

        public string Text { get; }

        public string Digest { get; }
    }

    /// The `.txt` names `directory` holds that `expected` does not, sorted.
    /// A group the oracle stopped emitting leaves its pair behind, and a
    /// hand-written file would otherwise be read by nothing and checked by
    /// nothing.
    static string[] Strays(string directory, HashSet<string> expected)
    {
        if (!Directory.Exists(directory))
        {
            return Array.Empty<string>();
        }
        return Directory
            .GetFiles(directory)
            .Select(Path.GetFileName)
            .Where(name => name is not null && !expected.Contains(name))
            .Select(name => name!)
            .OrderBy(name => name, StringComparer.Ordinal)
            .ToArray();
    }

    /// The ten fields both write methods touch, in the pin's assignment
    /// order, with the invariant culture for the double.
    static string Snapshot(RegionSettings settings) =>
        $"block_terraform={settings.BlockTerraform} block_fly={settings.BlockFly} " +
        $"allow_damage={settings.AllowDamage} allow_land_resell={settings.AllowLandResell} " +
        $"restrict_pushing={settings.RestrictPushing} allow_land_join_divide={settings.AllowLandJoinDivide} " +
        $"block_show_in_search={settings.BlockShowInSearch} agent_limit={settings.AgentLimit} " +
        $"object_bonus={settings.ObjectBonus.ToString("R", CultureInfo.InvariantCulture)} " +
        $"maturity={settings.Maturity}";

    static string Safe(Func<string> action)
    {
        try
        {
            return action();
        }
        catch (Exception error)
        {
            return $"EX:{error.GetType().Name}";
        }
    }

    static OSDMap MapOf(params (string Key, OSD Value)[] pairs)
    {
        var map = new OSDMap();
        foreach (var (key, value) in pairs)
        {
            map[key] = value;
        }
        return map;
    }

    static OSDArray MakeArray(params OSD[] values)
    {
        var array = new OSDArray();
        foreach (var value in values)
        {
            array.Add(value);
        }
        return array;
    }

    /// The coercion tables: AsBoolean, AsInteger and AsReal on every variant
    /// the pin's parsers can produce, called directly on the assemblies the
    /// pin links. Ferroan's osd_bool, osd_i32 and osd_f64 mirror these lines.
    static void CoerceCases(List<string> cases)
    {
        var oneEntryMap = new OSDMap();
        oneEntryMap["a"] = OSD.FromInteger(1);
        var oneElementArray = MakeArray(OSD.FromInteger(1));
        var epoch = new DateTime(1970, 1, 1, 0, 0, 0, DateTimeKind.Utc);

        (OSD Value, string Label)[] booleans =
        {
            (OSD.FromBoolean(true), "Boolean:true"),
            (OSD.FromBoolean(false), "Boolean:false"),
            (OSD.FromInteger(0), "Integer:0"),
            (OSD.FromInteger(1), "Integer:1"),
            (OSD.FromInteger(-3), "Integer:-3"),
            (OSD.FromReal(0.0), "Real:0"),
            (OSD.FromReal(2.5), "Real:2.5"),
            (OSD.FromReal(double.NaN), "Real:NaN"),
            (OSD.FromReal(-0.0), "Real:-0"),
            (OSD.FromString(""), "String:empty"),
            (OSD.FromString("0"), "String:0"),
            (OSD.FromString("false"), "String:false"),
            (OSD.FromString("FALSE"), "String:FALSE"),
            (OSD.FromString("yes"), "String:yes"),
            (OSD.FromString("true"), "String:true"),
            (OSD.FromString("False "), "String:False<space>"),
            (OSD.FromUUID(UUID.Parse("a3794f65-d89a-493e-935f-a84d4cb62320")), "UUID:non-nil"),
            (OSD.FromUUID(UUID.Zero), "UUID:nil"),
            (OSD.FromDate(new DateTime(2020, 1, 1, 5, 0, 0, DateTimeKind.Utc)), "Date"),
            (new OSDMap(), "Map:empty"),
            (oneEntryMap, "Map:one"),
            (new OSDArray(), "Array:empty"),
            (oneElementArray, "Array:one"),
            (OSD.FromBinary(new byte[] { 1 }), "Binary:one"),
            (OSD.FromBinary(new byte[0]), "Binary:empty"),
            (OSD.FromUri(new Uri("http://x/")), "URI"),
        };
        foreach (var (value, label) in booleans)
        {
            cases.Add($"coerce bool {label} -> {Safe(() => value.AsBoolean().ToString())}");
        }

        (OSD Value, string Label)[] integers =
        {
            (OSD.FromBoolean(true), "Boolean:true"),
            (OSD.FromBoolean(false), "Boolean:false"),
            (OSD.FromInteger(42), "Integer:42"),
            (OSD.FromInteger(-7), "Integer:-7"),
            (OSD.FromLong(long.MaxValue), "Long:max"),
            (OSD.FromLong(long.MinValue), "Long:min"),
            (OSD.FromReal(2.5), "Real:2.5"),
            (OSD.FromReal(-2.5), "Real:-2.5"),
            (OSD.FromReal(2.4), "Real:2.4"),
            (OSD.FromReal(3.5), "Real:3.5"),
            (OSD.FromReal(-3.5), "Real:-3.5"),
            (OSD.FromReal(0.5), "Real:0.5"),
            (OSD.FromReal(1.5), "Real:1.5"),
            (OSD.FromReal(-0.5), "Real:-0.5"),
            (OSD.FromReal(double.NaN), "Real:NaN"),
            (OSD.FromReal(1e300), "Real:1e300"),
            (OSD.FromReal(-1e300), "Real:-1e300"),
            (OSD.FromString("5"), "String:5"),
            (OSD.FromString("5.9"), "String:5.9"),
            (OSD.FromString("-3.2"), "String:-3.2"),
            (OSD.FromString("3.5"), "String:3.5"),
            (OSD.FromString("abc"), "String:abc"),
            (OSD.FromString(""), "String:empty"),
            (OSD.FromString("1e2"), "String:1e2"),
            (OSD.FromString(" 5 "), "String:<sp>5<sp>"),
            (OSD.FromString("1,000"), "String:1,000"),
            (OSD.FromString("1,00"), "String:1,00"),
            (OSD.FromString("1,000,"), "String:1,000,"),
            (OSD.FromString("1,,00"), "String:1,,00"),
            (OSD.FromString(",100"), "String:,100"),
            (OSD.FromString("NaN"), "String:NaN"),
            (OSD.FromString("Infinity"), "String:Infinity"),
            (OSD.FromString("-Infinity"), "String:-Infinity"),
            (OSD.FromString("infinity"), "String:infinity"),
            (OSD.FromString("Infinity "), "String:Infinity<space>"),
            (OSD.FromString("inf"), "String:inf"),
            (OSD.FromString("-NaN"), "String:-NaN"),
            (OSD.FromString("+NaN"), "String:+NaN"),
            (OSD.FromString("nAn"), "String:nAn"),
            (OSD.FromString("2147483648"), "String:2147483648"),
            (OSD.FromString("-2147483649"), "String:-2147483649"),
            (OSD.FromString("1e400"), "String:1e400"),
            (OSD.FromString("  +1,234.50  "), "String:<sp> +1,234.50<sp>"),
            // The whitespace outside the .NET skip set: `Double.TryParse`
            // under `Float | AllowThousands` fails on a leading or trailing
            // U+0085, U+00A0, U+2003 or U+3000, so the coercion answers 0 —
            // the review's cap-path failing case, where the pin's clamp then
            // takes the capacity itself.
            (OSD.FromString("\u00A05"), "String:<nbsp>5"),
            (OSD.FromString("5\u00A0"), "String:5<nbsp>"),
            (OSD.FromString("\u30005"), "String:<ideo>5"),
            // The trailing sign: `NumberStyles.Float` carries
            // `AllowLeadingSign` but not `AllowTrailingSign`, so the
            // cap's coercion refuses what the decimal parse takes.
            (OSD.FromString("5-"), "String:5-"),
            (OSD.FromString("1.5-"), "String:1.5-"),
            // The two set members the unicode rows measure only on the
            // Convert forms, and the two rejects above's family members:
            // the coercion path's own view of U+000B, U+000C, U+0085 and
            // U+2003.
            (OSD.FromString("\u000B5"), "String:<vtab>5"),
            (OSD.FromString("\u000C5"), "String:<ff>5"),
            (OSD.FromString("\u00855"), "String:<nel>5"),
            (OSD.FromString("\u20035"), "String:<emsp>5"),
            // The symbol retry the review's FIX measures: when the number
            // grammar fails, .NET retries the culture's symbol words on
            // `value.Trim()`, the Unicode white set, with one optional
            // leading sign. en-US `NaNSymbol` is `NaN` in any case and
            // `PositiveInfinitySymbol` is U+221E, so the padded NaN parses
            // (and floors to 0 like every NaN, which a failed parse also
            // answers) and the infinity symbol saturates the cast; the
            // `Infinity` and `inf` words above are not the en-US symbols
            // and stay 0.
            (OSD.FromString("\u00A0NaN"), "String:<nbsp>NaN"),
            (OSD.FromString("\u221E"), "String:<infty>"),
            (OSD.FromString("-\u221E"), "String:-<infty>"),
            (OSD.FromBinary(new byte[] { 0x00, 0x01, 0x00, 0x00 }), "Binary:00010000"),
            (OSD.FromBinary(new byte[] { 0xFF, 0xFF, 0xFF, 0xFF }), "Binary:FFFFFFFF"),
            (OSD.FromBinary(new byte[] { 1, 2 }), "Binary:short"),
            (OSD.FromBinary(new byte[0]), "Binary:empty"),
            (OSD.FromDate(new DateTime(1970, 1, 2, 0, 0, 0, DateTimeKind.Utc)), "Date:1970-01-02"),
            (OSD.FromDate(new DateTime(1969, 12, 31, 0, 0, 0, DateTimeKind.Utc)), "Date:pre-epoch"),
            (OSD.FromDate(epoch.AddSeconds(4294967295)), "Date:uint-max-seconds"),
            (OSD.FromDate(epoch.AddSeconds(4294967296)), "Date:one-past-uint-max"),
            (OSD.FromDate(epoch.AddSeconds(-86400)), "Date:one-day-before"),
            (MakeArray(OSD.FromInteger(0), OSD.FromInteger(1), OSD.FromInteger(0), OSD.FromInteger(0x10)), "Array4:00010010"),
            (MakeArray(OSD.FromInteger(9)), "Array1"),
            (MakeArray(OSD.FromInteger(300), OSD.FromInteger(0), OSD.FromInteger(0), OSD.FromInteger(0)), "Array4:wrap300"),
            (MakeArray(OSD.FromInteger(-1), OSD.FromInteger(0), OSD.FromInteger(0), OSD.FromInteger(0)), "Array4:neg1"),
            (MakeArray(OSD.FromInteger(0), OSD.FromBinary(new byte[] { 1 }), OSD.FromInteger(0), OSD.FromInteger(0)), "Array4:throwing-element"),
            (MakeArray(OSD.FromBinary(new byte[] { 1 }), OSD.FromInteger(0), OSD.FromInteger(0)), "Array3:throwing-first"),
            (OSD.FromUUID(SomeUuid), "UUID"),
            (new OSDMap(), "Map"),
            (OSD.FromUri(new Uri("http://x/")), "URI"),
        };
        foreach (var (value, label) in integers)
        {
            cases.Add($"coerce int {label} -> {Safe(() => value.AsInteger().ToString(CultureInfo.InvariantCulture))}");
        }

        (OSD Value, string Label)[] reals =
        {
            (OSD.FromBoolean(true), "Boolean:true"),
            (OSD.FromBoolean(false), "Boolean:false"),
            (OSD.FromInteger(3), "Integer:3"),
            (OSD.FromInteger(-2), "Integer:-2"),
            (OSD.FromReal(1.5), "Real:1.5"),
            (OSD.FromReal(0.0), "Real:0"),
            (OSD.FromReal(double.NaN), "Real:NaN"),
            (OSD.FromReal(double.PositiveInfinity), "Real:Infinity"),
            (OSD.FromString("1.5"), "String:1.5"),
            (OSD.FromString("2"), "String:2"),
            (OSD.FromString("abc"), "String:abc"),
            (OSD.FromString(""), "String:empty"),
            (OSD.FromString("1e3"), "String:1e3"),
            // The word forms and the overflow form on the real side: the
            // integer rows answer 0 for the words, and the real coercion's
            // styles are not yet measured here.
            (OSD.FromString("Infinity"), "String:Infinity"),
            (OSD.FromString("-Infinity"), "String:-Infinity"),
            (OSD.FromString("NaN"), "String:NaN"),
            (OSD.FromString("-NaN"), "String:-NaN"),
            (OSD.FromString("nan"), "String:nan"),
            (OSD.FromString("inf"), "String:inf"),
            (OSD.FromString("1e400"), "String:1e400"),
            (OSD.FromString("1,000"), "String:1,000"),
            (OSD.FromString(" +1,234.50  "), "String:<sp> +1,234.50<sp>"),
            (OSD.FromString("\u00A05"), "String:<nbsp>5"),
            (OSD.FromString("\u30005"), "String:<ideo>5"),
            (OSD.FromString("5-"), "String:5-"),
            (OSD.FromString("1.5-"), "String:1.5-"),
            (OSD.FromString("\u000B5"), "String:<vtab>5"),
            (OSD.FromString("\u000C5"), "String:<ff>5"),
            (OSD.FromString("\u00855"), "String:<nel>5"),
            (OSD.FromString("\u20035"), "String:<emsp>5"),
            // The symbol retry on the real side, the review's FIX: when the
            // grammar fails, .NET retries the culture's symbol words on
            // `value.Trim()`, every `char.IsWhiteSpace` character, minus one
            // optional leading sign, matched against en-US `NaNSymbol` (`NaN`,
            // any case) and `PositiveInfinitySymbol` (U+221E, signed). A
            // U+00A0- or U+3000-padded NaN parses where the grammar's own white
            // set refuses the same padding on a number (the `<nbsp>5` row
            // above), the sign must sit beside the symbol (the `-<nbsp>nan`
            // row fails: interior white is not trimmed twice), and neither
            // symbol concatenates. The words `Infinity` and `inf` above are
            // not the en-US symbols. The (260) path is untouched:
            // `Convert.ToDecimal` and `Convert.ToInt16` throw on every one of
            // these (measured for this round).
            (OSD.FromString("\u00A0NaN"), "String:<nbsp>NaN"),
            (OSD.FromString("NaN\u3000"), "String:NaN<ideo>"),
            (OSD.FromString("\u00A0-nan"), "String:<nbsp>-nan"),
            (OSD.FromString("-\u00A0nan"), "String:-<nbsp>nan"),
            (OSD.FromString("\u221E"), "String:<infty>"),
            (OSD.FromString("-\u221E"), "String:-<infty>"),
            (OSD.FromString("+\u221E"), "String:+<infty>"),
            (OSD.FromString("\u00A0\u221E"), "String:<nbsp><infty>"),
            (OSD.FromString("\u221E\u221E"), "String:<infty><infty>"),
            (OSD.FromLong(7), "Long:7"),
            (OSD.FromBinary(new byte[] { 1, 2, 3, 4 }), "Binary"),
            (OSD.FromDate(new DateTime(1970, 1, 2, 0, 0, 0, DateTimeKind.Utc)), "Date"),
            (OSD.FromUUID(SomeUuid), "UUID"),
            (new OSDMap(), "Map"),
            (OSD.FromUri(new Uri("http://x/")), "URI"),
        };
        foreach (var (value, label) in reals)
        {
            cases.Add($"coerce real {label} -> {Safe(() => value.AsReal().ToString("R", CultureInfo.InvariantCulture))}");
        }
    }

    /// The Unicode digit rows, measured on both paths that meet them: the
    /// (260) conversion's Convert calls — `Convert.ToInt16(Convert.ToDecimal(s,
    /// Culture.NumberFormatInfo))` for the agent limit, `(float)Convert.ToDecimal(s,
    /// Culture.NumberFormatInfo)` for the bonus and `Convert.ToInt16(s)` for the
    /// mature level, under the en-US culture the run pins — and the OSD String
    /// overrides' `Double.TryParse` behind the cap's coercions. Ferroan's
    /// scanners are ASCII-only; these rows settle whether that matches the
    /// pinned runtime.
    static void UnicodeCases(List<string> cases)
    {
        var culture = CultureInfo.GetCultureInfo("en-US");
        void Row(string name, Func<string> action) => cases.Add($"unicode {name} -> {Safe(action)}");

        Row("Convert.ToDecimal fullwidth-12", () =>
            Convert.ToDecimal("１２", culture.NumberFormat).ToString("R", CultureInfo.InvariantCulture));
        Row("Convert.ToDecimal arabic-indic-20", () =>
            Convert.ToDecimal("٢٠", culture.NumberFormat).ToString("R", CultureInfo.InvariantCulture));
        Row("Convert.ToInt16 nested fullwidth-12", () =>
            Convert.ToInt16(Convert.ToDecimal("１２", culture.NumberFormat)).ToString(CultureInfo.InvariantCulture));
        Row("Convert.ToInt16 single arabic-indic-20", () =>
            Convert.ToInt16("٢٠").ToString(CultureInfo.InvariantCulture));
        Row("Convert.ToInt16 single arabic-indic-123", () =>
            Convert.ToInt16("١٢٣").ToString(CultureInfo.InvariantCulture));
        Row("Convert.ToInt16 mixed ascii-fullwidth", () =>
            Convert.ToInt16("2０").ToString(CultureInfo.InvariantCulture));
        Row("OSD AsInteger fullwidth-12", () =>
            OSD.FromString("１２").AsInteger().ToString(CultureInfo.InvariantCulture));
        Row("OSD AsReal arabic-indic-20", () =>
            OSD.FromString("٢٠").AsReal().ToString("R", CultureInfo.InvariantCulture));
        Row("OSD AsInteger arabic-indic-20", () =>
            OSD.FromString("٢٠").AsInteger().ToString(CultureInfo.InvariantCulture));

        // The whitespace the .NET number parsers skip is U+0009-U+000D and
        // U+0020 only: a leading or trailing U+0085, U+00A0, U+2003 or
        // U+3000 makes `Convert.ToDecimal`, the single-argument
        // `Convert.ToInt16` and the `Double.TryParse` behind the OSD
        // coercions fail, while the two ASCII controls the set carries
        // parse. These are the measurements docs/found/Q616.md's trim
        // assumption rested on; the (260) and cap rows above and in the
        // coerce tables pin the same set on the paths the write runs.
        Row("Convert.ToDecimal nbsp-5", () =>
            Convert.ToDecimal("\u00A05", culture.NumberFormat).ToString("R", CultureInfo.InvariantCulture));
        Row("Convert.ToDecimal 5-nbsp", () =>
            Convert.ToDecimal("5\u00A0", culture.NumberFormat).ToString("R", CultureInfo.InvariantCulture));
        Row("Convert.ToDecimal ideo-5", () =>
            Convert.ToDecimal("\u30005", culture.NumberFormat).ToString("R", CultureInfo.InvariantCulture));
        Row("Convert.ToDecimal nel-5", () =>
            Convert.ToDecimal("\u00855", culture.NumberFormat).ToString("R", CultureInfo.InvariantCulture));
        Row("Convert.ToDecimal emsp-5", () =>
            Convert.ToDecimal("\u20035", culture.NumberFormat).ToString("R", CultureInfo.InvariantCulture));
        Row("Convert.ToInt16 single ideo-20", () =>
            Convert.ToInt16("\u300020").ToString(CultureInfo.InvariantCulture));
        Row("Convert.ToInt16 single nbsp-20", () =>
            Convert.ToInt16("\u00A020").ToString(CultureInfo.InvariantCulture));
        Row("Convert.ToInt16 single vtab-5", () =>
            Convert.ToInt16("\u000B5").ToString(CultureInfo.InvariantCulture));
        Row("Convert.ToInt16 single ff-5", () =>
            Convert.ToInt16("\u000C5").ToString(CultureInfo.InvariantCulture));
        Row("OSD AsInteger nbsp-5", () =>
            OSD.FromString("\u00A05").AsInteger().ToString(CultureInfo.InvariantCulture));
        Row("OSD AsReal nbsp-5", () =>
            OSD.FromString("\u00A05").AsReal().ToString("R", CultureInfo.InvariantCulture));
        Row("OSD AsReal ideo-5", () =>
            OSD.FromString("\u30005").AsReal().ToString("R", CultureInfo.InvariantCulture));
    }

    /// The (260) conversion tables the Rust conversion tests mirror, through
    /// the same Convert calls the pin makes at `LLClientView.cs` 11036-11038:
    /// parameter 4's `Convert.ToInt16(Convert.ToDecimal(s, NumberFormatInfo))`
    /// (the round comes before the range check, ties to even), parameter 5's
    /// `(float)Convert.ToDecimal(s, NumberFormatInfo)` and parameter 6's
    /// `Convert.ToInt16(s)`. The culture is the en-US the run pins. A row
    /// that throws records `EX:<Type>`.
    static void Convert260Cases(List<string> cases)
    {
        var culture = CultureInfo.GetCultureInfo("en-US");
        // The label escapes the whitespace the trim rows carry, including
        // the codepoints outside the set the .NET parsers skip, so a fixture
        // line names its input without an invisible character in it.
        string Label(string s) => s
            .Replace("\\", "\\\\")
            .Replace("\t", "\\t")
            .Replace("\n", "\\n")
            .Replace("\r", "\\r")
            .Replace("\u000B", "\\u000B")
            .Replace("\u000C", "\\u000C")
            .Replace("\u0085", "\\u0085")
            .Replace("\u00A0", "\\u00A0")
            .Replace("\u2003", "\\u2003")
            .Replace("\u3000", "\\u3000")
            .Replace("\u221E", "<infty>");

        // Parameter 4: the nested Convert pair, the i16 boundary set with
        // the range rows the conversion's tests carry beyond it, and the
        // four runs the conversion's doc names as range throws — the
        // nested form records every one of them throwing, and the float
        // form below that the first of them parses (1.23e28 fits the
        // decimal maximum) while the other three throw at the parse.
        foreach (var s in new[]
        {
            "100", "20", "32767", "32768", "-32768", "-32769", "32767.6",
            "32767.5", "32767.4", "32767.4999", "-32768.5", "-32768.4",
            "-32768.6", "-32767.5", "32766.6", "-32767.6",
            "40000", "-40000", "2147483647", "2147483648", "1000000,000000",
            "79228162514264337593543950335",
            "12345678901234567890123456789.5", "340282350000000000000000000000",
            "99999999999999999999999999999", "79228162514264337593543950336",
        })
        {
            cases.Add($"convert260 int16(decimal [{Label(s)}]) -> {Safe(() =>
                Convert.ToInt16(Convert.ToDecimal(s, culture.NumberFormat))
                    .ToString(CultureInfo.InvariantCulture))}");
        }

        // The grammar of the nested parse, the rows the conversion's doc
        // and tests fix: group commas wherever a digit came before them
        // in the integer part, the point forms, the trim and sign rules,
        // the fraction digits past the 28th, the comma run that parses
        // into an i16 overflow, and the format rejects.
        foreach (var s in new[]
        {
            "1,000", "1,00", "10,00", "1,000,", "1,,00", "1,2,3", "5,,",
            "0,0", "+5,", "+5,000.5", "+5",
            "5.", ".5", "-.5", "0.", "+.5", "1.5", "5.55", "5.9",
            "00.50", "007", "-007", "-0",
            " 12 ", "\t5", "5\n",
            "1.00000000000000000000000000001", "0.00000000000000000000000000001",
            "1,000,000",
            ",100", "+,100", "-,100", ",5", ",,5", "1.000,5", "1,000.5,",
            ".", "1.5.5", "1.2.3", "", " ", "--1", "+-1", "+", "-", "1e2",
            ".,", "abc",
        })
        {
            cases.Add($"convert260 int16(decimal [{Label(s)}]) -> {Safe(() =>
                Convert.ToInt16(Convert.ToDecimal(s, culture.NumberFormat))
                    .ToString(CultureInfo.InvariantCulture))}");
        }

        // The trailing sign: `NumberStyles.Number` carries
        // `AllowTrailingSign`, so a sign may follow the digits — with the
        // style's white on either side of it — when no leading sign was
        // read. The rows pin where it parses, where the doubled or
        // misplaced sign throws, and the rounding the i16 channel shows
        // (`1.5-` is -1.5, which `ToInt16` rounds to -2).
        foreach (var s in new[]
        {
            "5-", "20-", "5+", " 5- ", "5 -", "5- ", "5 - ", " 5 -",
            "1.5-", "1,000-", "5.-", "-5-", "+5+", "5-5", "- 5-", "5--",
            "5 - -", "-5 -", "5 - 5", "5 5",
        })
        {
            cases.Add($"convert260 int16(decimal [{Label(s)}]) -> {Safe(() =>
                Convert.ToInt16(Convert.ToDecimal(s, culture.NumberFormat))
                    .ToString(CultureInfo.InvariantCulture))}");
        }

        // Parameter 5: the float cast of the decimal parse, the table's
        // parses and its two overflow throws.
        foreach (var s in new[]
        {
            "1.5", "2.0", "-0.5", "0.1", "16777217", "0.0000001",
            "1.0000000000000000000000000001", "0.30000000000000004",
            "12345678901234567890", "79228162514264337593543950335",
            "-79228162514264337593543950335", "340282350000000000000000000000",
            "12345678901234567890123456789.5",
            "99999999999999999999999999999", "79228162514264337593543950336",
        })
        {
            cases.Add($"convert260 float-decimal [{Label(s)}] -> {Safe(() =>
                ((float)Convert.ToDecimal(s, culture.NumberFormat))
                    .ToString("R", CultureInfo.InvariantCulture))}");
        }

        // The trailing sign on the float channel: the same parse, widened
        // to f32 (`(float)(-1.5)` is -1.5, the i16 channel's -2 above).
        foreach (var s in new[] { "5-", "1.5-", "5+", " 5- ", "-5-", "1,000-" })
        {
            cases.Add($"convert260 float-decimal [{Label(s)}] -> {Safe(() =>
                ((float)Convert.ToDecimal(s, culture.NumberFormat))
                    .ToString("R", CultureInfo.InvariantCulture))}");
        }

        // The exact decimal the parse produces, for the runs whose digits
        // pass the 96-bit coefficient or the 28-digit scale: the rounding
        // rule the i16 and f32 channels cannot show. A row that throws
        // records EX:<Type>.
        foreach (var s in new[]
        {
            "12345678901234567890123456789.5",
            "12345678901234567890123456788.5",
            "1234567890123456789012345678.95",
            "79228162514264337593543950335.5",
            "79228162514264337593543950335.4",
            "1.00000000000000000000000000006",
            "340282350000000000000000000000.5",
            "12345678901234567890123456789.123456789012345678901234567890123456789",
            "12345678901234567890123456789.59999999999999999999999999999",
            "1.49999999999999999999999999995",
            "1.00000000000000000000000000005000000000",
            "79228162514264337593543950335.00000000000000000000000000001",
            "7922816251426433759354395033.70000000000000000000000000001",
        })
        {
            cases.Add($"convert260 decimal [{Label(s)}] -> {Safe(() =>
                Convert.ToDecimal(s, culture.NumberFormat).ToString(CultureInfo.InvariantCulture))}");
        }

        // The trailing sign on the exact decimal: the value the parse keeps,
        // which the i16 and f32 channels round above.
        foreach (var s in new[] { "5-", "1.5-", "5+", " 5- ", "1,000-", "5.-" })
        {
            cases.Add($"convert260 decimal [{Label(s)}] -> {Safe(() =>
                Convert.ToDecimal(s, culture.NumberFormat).ToString(CultureInfo.InvariantCulture))}");
        }

        // Parameter 6: the single-argument Convert.ToInt16, the parses with
        // their trim, the format rejects and the overflow set.
        foreach (var s in new[]
        {
            "20", " 20 ", "+20", "-20", "32767", "-32768", "007", "\t5",
            "5\n", "5 ", " 5",
        })
        {
            cases.Add($"convert260 int16 [{Label(s)}] -> {Safe(() =>
                Convert.ToInt16(s).ToString(CultureInfo.InvariantCulture))}");
        }
        foreach (var s in new[]
        {
            "1,000", "0x10", "twenty", "", "   ", "5.0", ".", "-", "+", "5.9",
            "1e2", "１２", "٢٠", "2０", "32768", "-32769",
            "9223372036854775807", "9223372036854775808",
            "1" + new string('0', 40),
        })
        {
            cases.Add($"convert260 int16 [{Label(s)}] -> {Safe(() =>
                Convert.ToInt16(s).ToString(CultureInfo.InvariantCulture))}");
        }

        // The trailing sign and the whitespace outside the .NET skip set on
        // the paths that must refuse them. Parameter 6's
        // `Convert.ToInt16(string)` runs `NumberStyles.Integer`, which
        // carries no `AllowTrailingSign`, and every parser here skips only
        // U+0009-U+000D and U+0020, so a leading or trailing U+0085,
        // U+00A0, U+2003 or U+3000 fails the grammar while the two ASCII
        // controls the set carries (U+000B, U+000C) parse. The decimal
        // parser takes the trailing sign, the rows above pin it.
        foreach (var s in new[]
        {
            "5-", " 5- ", "5 -", "\u300020", "\u00A020", "\u200320",
            "\u000B5", "\u000C5",
        })
        {
            cases.Add($"convert260 int16 [{Label(s)}] -> {Safe(() =>
                Convert.ToInt16(s).ToString(CultureInfo.InvariantCulture))}");
        }
        foreach (var s in new[] { "\u00A05", "5\u00A0", "\u30005" })
        {
            cases.Add($"convert260 int16(decimal [{Label(s)}]) -> {Safe(() =>
                Convert.ToInt16(Convert.ToDecimal(s, culture.NumberFormat))
                    .ToString(CultureInfo.InvariantCulture))}");
        }
        foreach (var s in new[] { "\u00A05", "\u30005" })
        {
            cases.Add($"convert260 float-decimal [{Label(s)}] -> {Safe(() =>
                ((float)Convert.ToDecimal(s, culture.NumberFormat))
                    .ToString("R", CultureInfo.InvariantCulture))}");
        }

        // The cap's symbol words on the (260) paths. The coercion's
        // `Double.TryParse` retries them on the Unicode trim when the number
        // grammar fails; none of the three `Convert` forms has a symbol
        // fallback, so each throws where the coercion now answers a number.
        // These rows are what keeps the retry a cap-only change: a parameter
        // carrying one of them posts nothing, as `set_region_info_rejects`
        // asserts for all five on all three parameters.
        foreach (var s in new[] { "\u221E", "-\u221E", "+\u221E", "NaN", "\u00A0NaN" })
        {
            cases.Add($"convert260 int16(decimal [{Label(s)}]) -> {Safe(() =>
                Convert.ToInt16(Convert.ToDecimal(s, culture.NumberFormat))
                    .ToString(CultureInfo.InvariantCulture))}");
            cases.Add($"convert260 int16 [{Label(s)}] -> {Safe(() =>
                Convert.ToInt16(s).ToString(CultureInfo.InvariantCulture))}");
            cases.Add($"convert260 float-decimal [{Label(s)}] -> {Safe(() =>
                ((float)Convert.ToDecimal(s, culture.NumberFormat))
                    .ToString("R", CultureInfo.InvariantCulture))}");
        }
    }

    /// The two client-stack helpers the (260) parameter decodes run through:
    /// OpenMetaverse's Utils.BytesToString (UtilsConversions.cs 1894-1902, in
    /// the UtopiaSkye.OpenMetaverse assembly the pin links) and
    /// LLClientView's private static convertParamStringToBool
    /// (LLClientView.cs 6491-6500), reached by reflection because the method
    /// is private. The byte rows pin the single trailing NUL drop, the kept
    /// embedded NULs, the UTF-8 decode and the per-byte replacement of
    /// invalid sequences; the bool rows pin the exact comparison against
    /// "1", "y", "yes" and "t" in any casing, with no trimming.
    static void Param260Cases(List<string> cases)
    {
        string Show(string text) => text
            .Replace("\\", "\\\\")
            .Replace("\t", "\\t")
            .Replace("\n", "\\n")
            .Replace("\r", "\\r")
            .Replace("\0", "\\0");

        var byteCases = new (string Label, byte[] Bytes)[]
        {
            ("", Array.Empty<byte>()),
            ("\\0", new byte[] { 0 }),
            ("a\\0", Encoding.UTF8.GetBytes("a\0")),
            ("a\\0\\0", Encoding.UTF8.GetBytes("a\0\0")),
            ("a\\0b", Encoding.UTF8.GetBytes("a\0b")),
            ("éü", Encoding.UTF8.GetBytes("éü")),
            ("\\xff\\xfeA", new byte[] { 0xff, 0xfe, 0x41 }),
        };
        foreach (var (label, bytes) in byteCases)
        {
            cases.Add($"param260 bytes [{label}] -> \"{Show(Utils.BytesToString(bytes))}\"");
        }

        var convert = typeof(OpenSim.Region.ClientStack.LindenUDP.LLClientView)
            .GetMethod("convertParamStringToBool", BindingFlags.NonPublic | BindingFlags.Static);
        if (convert is null)
        {
            throw new InvalidOperationException(
                "the pin's LLClientView has no private static convertParamStringToBool");
        }
        foreach (var text in new[]
        {
            "1", "Y", "y", "YES", "Yes", "T", "t", "TRUE", "True", "true",
            "0", "yes ", "", "  y", "2", "TRUE ",
        })
        {
            cases.Add($"param260 bool [{Show(text)}] -> {Safe(() =>
                ((bool)convert.Invoke(null, new object[] { Encoding.UTF8.GetBytes(text) }))
                    .ToString())}");
        }
    }

    /// One case of the real `SetRegionInfobyCap`: a fresh `RegionSettings`,
    /// the map, the call, and the settings after it. A coercion that throws
    /// escapes the method with the earlier assignments in place, which is
    /// the snapshot below, and Ferroan's model-only write mirrors.
    static void CapCases(List<string> cases, World world)
    {
        void Cap(string name, OSDMap map)
        {
            world.Scene.RegionInfo.RegionSettings = new RegionSettings();
            string outcome;
            try
            {
                bool ok = world.Estate.SetRegionInfobyCap(map);
                outcome = $"returned={ok} throw=none {Snapshot(world.Scene.RegionInfo.RegionSettings)}";
            }
            catch (Exception error)
            {
                outcome = $"returned=- throw={error.GetType().Name} {Snapshot(world.Scene.RegionInfo.RegionSettings)}";
            }
            cases.Add($"cap {name} -> {outcome}");
        }

        Cap("fresh-empty", MapOf());
        Cap("full", MapOf(
            ("block_terraform", OSD.FromBoolean(true)),
            ("block_fly", OSD.FromBoolean(true)),
            ("allow_damage", OSD.FromBoolean(true)),
            ("allow_land_resell", OSD.FromBoolean(false)),
            ("agent_limit", OSD.FromInteger(40)),
            ("prim_bonus", OSD.FromReal(1.5)),
            ("sim_access", OSD.FromInteger(20)),
            ("restrict_pushobject", OSD.FromBoolean(true)),
            ("allow_parcel_changes", OSD.FromBoolean(true)),
            ("block_parcel_search", OSD.FromBoolean(true))));

        foreach (int value in new[] { -2147483648, -5, 0, 1, 2, 40, 100, 101, 2147483647 })
        {
            Cap($"clamp-agent_limit-{value}", MapOf(("agent_limit", OSD.FromInteger(value))));
        }
        foreach (int value in new[] { -2147483648, -1, 0, 13, 14, 21, 22, 100, 2147483647 })
        {
            Cap($"bucket-sim_access-{value}", MapOf(("sim_access", OSD.FromInteger(value))));
        }

        // The coercions through the walk, where the clamp or the bucket does
        // not hide the converted value.
        Cap("walk-agent_limit-string-5.9", MapOf(("agent_limit", OSD.FromString("5.9"))));
        Cap("walk-agent_limit-real-3.5", MapOf(("agent_limit", OSD.FromReal(3.5))));
        Cap("walk-agent_limit-binary-4", MapOf(("agent_limit", OSD.FromBinary(new byte[] { 0, 1, 0, 0 }))));
        Cap("walk-agent_limit-date", MapOf(("agent_limit", OSD.FromDate(new DateTime(1970, 1, 2, 0, 0, 0, DateTimeKind.Utc)))));
        Cap("walk-agent_limit-array4", MapOf(("agent_limit", MakeArray(OSD.FromInteger(0), OSD.FromInteger(0), OSD.FromInteger(1), OSD.FromInteger(0)))));
        Cap("walk-prim_bonus-string-1e3", MapOf(("prim_bonus", OSD.FromString("1e3"))));
        Cap("walk-prim_bonus-real-2.5", MapOf(("prim_bonus", OSD.FromReal(2.5))));
        Cap("walk-prim_bonus-string-abc", MapOf(("prim_bonus", OSD.FromString("abc"))));
        Cap("walk-block_terraform-string-False-space", MapOf(("block_terraform", OSD.FromString("False "))));
        Cap("walk-block_terraform-real-NaN", MapOf(("block_terraform", OSD.FromReal(double.NaN))));
        Cap("walk-block_terraform-URI", MapOf(("block_terraform", OSD.FromUri(new Uri("http://x/")))));
        Cap("walk-sim_access-string-21", MapOf(("sim_access", OSD.FromString("21"))));
        // The review's failing case end to end: a cap body whose prim_bonus
        // is a U+00A0-padded NaN. The walk takes `tmp.AsReal()`
        // (EstateManagementModule.cs 604-605) and the pin stores
        // ObjectBonus NaN, where a grammar-only parse stored 0.
        Cap("walk-prim_bonus-string-nbsp-NaN", MapOf(("prim_bonus", OSD.FromString("\u00A0NaN"))));
        // The follow-up's infinity symbol through the walk: sim_access's
        // AsInteger saturates to int.MaxValue and the bucket takes
        // maturity 2; prim_bonus stores Infinity (the snapshot's R format
        // prints both under the invariant culture).
        Cap("walk-sim_access-string-infinity", MapOf(("sim_access", OSD.FromString("\u221E"))));
        Cap("walk-prim_bonus-string-infinity", MapOf(("prim_bonus", OSD.FromString("\u221E"))));

        // The throws: the short binary and the array element that coerces to
        // one. The snapshot shows the keys assigned before the escape.
        Cap("throw-agent_limit-binary-short", MapOf(("agent_limit", OSD.FromBinary(new byte[] { 1, 2 }))));
        Cap("throw-agent_limit-array-element", MapOf(("agent_limit", MakeArray(OSD.FromInteger(0), OSD.FromBinary(new byte[] { 1 }), OSD.FromInteger(0), OSD.FromInteger(0)))));
        Cap("throw-sim_access-binary-short", MapOf(("sim_access", OSD.FromBinary(new byte[] { 1, 2, 3 }))));
        // The walk order between the two throwing keys: prim_bonus (6th) is
        // assigned before sim_access (7th) throws, and restrict_pushobject
        // (8th) is never reached. A walk that ordered the two throwing keys
        // the other way would leave object_bonus at its fresh value.
        Cap("order-prim_bonus-before-sim_access-throw", MapOf(
            ("prim_bonus", OSD.FromReal(2.0)),
            ("sim_access", OSD.FromBinary(new byte[] { 1, 2, 3 })),
            ("restrict_pushobject", OSD.FromBoolean(true))));
        Cap("partial-throw", MapOf(
            ("block_terraform", OSD.FromBoolean(true)),
            ("agent_limit", OSD.FromBinary(new byte[] { 1, 2 })),
            ("prim_bonus", OSD.FromReal(2.0)),
            ("sim_access", OSD.FromInteger(20)),
            ("restrict_pushobject", OSD.FromBoolean(true))));
    }

    /// The private `EstateSetRegionInfoHandler` (540-568), the (260) write's
    /// destination, through reflection: the assignments, the clamp, the
    /// bucket and the `blockLandResell` negation the handler applies to the
    /// nine converted parameters.
    static void HandlerCases(List<string> cases, World world)
    {
        MethodInfo method = typeof(EstateManagementModule).GetMethod(
            "EstateSetRegionInfoHandler", BindingFlags.NonPublic | BindingFlags.Instance);
        if (method == null)
        {
            throw new InvalidOperationException("EstateSetRegionInfoHandler was not found");
        }

        void Handler(
            string name,
            bool blockTerraform,
            bool noFly,
            bool allowDamage,
            bool blockLandResell,
            int maxAgents,
            float objectBonusFactor,
            int matureLevel,
            bool restrictPushObject,
            bool allowParcelChanges)
        {
            world.Scene.RegionInfo.RegionSettings = new RegionSettings();
            string outcome;
            try
            {
                method.Invoke(world.Estate, new object[]
                {
                    blockTerraform, noFly, allowDamage, blockLandResell, maxAgents,
                    objectBonusFactor, matureLevel, restrictPushObject, allowParcelChanges,
                });
                outcome = Snapshot(world.Scene.RegionInfo.RegionSettings);
            }
            catch (Exception error)
            {
                outcome = $"EX:{(error is TargetInvocationException inner ? inner.InnerException : error)?.GetType().Name}";
            }
            cases.Add($"handler {name} -> {outcome}");
        }

        Handler("identity", true, false, true, false, 100, 1.5f, 20, true, false);
        Handler("block_land_resell_true", true, false, true, true, 100, 1.5f, 20, true, false);
        Handler("max_agents_1", true, false, true, false, 1, 1.5f, 20, true, false);
        Handler("max_agents_0", true, false, true, false, 0, 1.5f, 20, true, false);
        Handler("max_agents_negative", true, false, true, false, -5, 1.5f, 20, true, false);
        Handler("max_agents_101", true, false, true, false, 101, 1.5f, 20, true, false);
        Handler("mature_13", true, false, true, false, 100, 1.5f, 13, true, false);
        Handler("mature_14", true, false, true, false, 100, 1.5f, 14, true, false);
        Handler("mature_21", true, false, true, false, 100, 1.5f, 21, true, false);
        Handler("mature_22", true, false, true, false, 100, 1.5f, 22, true, false);
        Handler("object_bonus_0.1", true, false, true, false, 100, 0.1f, 20, true, false);
        Handler("object_bonus_2.5", true, false, true, false, 100, 2.5f, 20, true, false);
    }

    /// The gate both write paths ask with `ownerCommand` false
    /// (`DispatchRegionInfo.cs` 30, `LLClientView.cs` 11031), through the
    /// real permissions module the scene registers. The (260)
    /// `estatechangecovenantid` case asks the same gate with the same
    /// `ownerCommand: false` (`LLClientView.cs` 11138, Q724), so these four
    /// rows are its gate rows too.
    static void GateCases(List<string> cases, World world)
    {
        cases.Add($"gate owner -> {world.Scene.Permissions.CanIssueEstateCommand(OwnerId, false)}");
        cases.Add($"gate manager -> {world.Scene.Permissions.CanIssueEstateCommand(ManagerId, false)}");
        cases.Add($"gate stranger -> {world.Scene.Permissions.CanIssueEstateCommand(StrangerId, false)}");
        cases.Add($"gate nil -> {world.Scene.Permissions.CanIssueEstateCommand(UUID.Zero, false)}");
    }

    /// Q724 (P5.17): the covenant write and the covenant reply, in two
    /// groups: `covenant260` carries the write and uuid rows, `covenantreply`
    /// the reply rows. The write rows run the private
    /// `HandleChangeEstateCovenantRequest` (`EstateManagementModule.cs`
    /// 787-796) through reflection on a seeded `RegionSettings`, with the
    /// settings' `OnSave` event and the module's `OnRegionInfoChange` event
    /// subscribed, so each row records what the handler's `Save()` and
    /// `TriggerRegionInfoChange()` did: the stored covenant, the stamp's
    /// relation to the call's own before/after seconds, the save payload and
    /// the trigger count. The `twice` rows run the handler twice on one seed,
    /// the shape a two-block (260) packet's `foreach` fires.
    ///
    /// The reply is recorded in two halves. The handler row runs the private
    /// `HandleEstateCovenantRequest` (1922-1924) on the real scene with a
    /// `DispatchProxy` client that records the id handed to
    /// `SendEstateCovenantInformation`, proving the one field the handler
    /// reads. The packet rows encode `EstateCovenantReplyPacket` on the pin's
    /// own assembly with the four fields `SendEstateCovenantInformation`
    /// (`LLClientView.cs` 6679-6689) assigns — the covenant id, the stamp
    /// through the method's own `(uint)` cast, the estate name through
    /// `Utils.StringToBytes` and the estate owner — and record the whole
    /// `ToBytes()`, header included. The four assignments are one line each
    /// and are audited from the source; the casts and conversions in them run
    /// as .NET's own here.
    static void CovenantCases(CaseGroup covenant260, CaseGroup covenantreply, World world)
    {
        CovenantWriteCases(covenant260.Rows, world);
        CovenantUuidCases(covenant260.Rows);
        CovenantReplyCases(covenantreply.Rows, world);
    }

    /// A `RegionSettings` seeded with a covenant and a stamp the packet rows
    /// never use, so a write that assigned nothing, or a reply that read a
    /// default, could not match. The stamp 1234567 is far below any current
    /// Unix second, so a replaced stamp is in range and the seed is not.
    static RegionSettings SeededCovenant(UUID covenant)
    {
        var settings = new RegionSettings();
        settings.Covenant = covenant;
        settings.CovenantChangedDateTime = 1234567;
        return settings;
    }

    static bool InRange(int value, int before, int after) => value >= before && value <= after;

    static void CovenantWriteCases(List<string> cases, World world)
    {
        MethodInfo method = typeof(EstateManagementModule).GetMethod(
            "HandleChangeEstateCovenantRequest", BindingFlags.NonPublic | BindingFlags.Instance);
        if (method == null)
        {
            throw new InvalidOperationException("HandleChangeEstateCovenantRequest was not found");
        }

        UUID oldCovenant = UUID.Parse("00000000-0000-0000-0000-0000000000d1");
        UUID newCovenant = UUID.Parse("00000000-0000-0000-0000-0000000000d2");
        UUID thirdCovenant = UUID.Parse("00000000-0000-0000-0000-0000000000d3");

        void Write(string name, RegionSettings settings, UUID covenant)
        {
            UUID? savedCovenant = null;
            int savedStamp = 0;
            int saves = 0;
            RegionSettings.SaveDelegate onSave = rs =>
            {
                saves++;
                savedCovenant = rs.Covenant;
                savedStamp = rs.CovenantChangedDateTime;
            };
            settings.OnSave += onSave;
            int changes = 0;
            UUID changedRegion = UUID.Zero;
            ChangeDelegate onChange = region =>
            {
                changes++;
                changedRegion = region;
            };
            world.Estate.OnRegionInfoChange += onChange;

            int before = Util.UnixTimeSinceEpoch();
            string outcome;
            try
            {
                // The handler's `remoteClient` is used only by the commented
                // out debug log at 790-791, so null is the pin's own silent
                // path and not a stand-in's.
                method.Invoke(world.Estate, new object?[] { null, covenant });
                outcome = "ok";
            }
            catch (Exception error)
            {
                outcome =
                    $"EX:{(error is TargetInvocationException inner ? inner.InnerException : error)?.GetType().Name}";
            }
            int after = Util.UnixTimeSinceEpoch();
            settings.OnSave -= onSave;
            world.Estate.OnRegionInfoChange -= onChange;

            cases.Add(
                $"covenant260 write {name} -> {outcome} " +
                $"covenant={settings.Covenant} " +
                $"stamp_in_range={InRange(settings.CovenantChangedDateTime, before, after)} " +
                $"saves={saves} " +
                $"saved_covenant={(savedCovenant?.ToString() ?? "none")} " +
                $"saved_stamp_in_range={(saves > 0 ? InRange(savedStamp, before, after).ToString() : "na")} " +
                $"changes={changes} " +
                $"changed_region_matches={changedRegion == world.Scene.RegionInfo.RegionID}");
        }

        var seeded = SeededCovenant(oldCovenant);
        world.Scene.RegionInfo.RegionSettings = seeded;
        Write("new_id", seeded, newCovenant);

        seeded = SeededCovenant(oldCovenant);
        world.Scene.RegionInfo.RegionSettings = seeded;
        // The handler has no zero-id guard, unlike the terrain writes'
        // (`EstateManagementModule.cs` 637-638): a zero covenant stores.
        Write("zero_id", seeded, UUID.Zero);

        seeded = SeededCovenant(oldCovenant);
        world.Scene.RegionInfo.RegionSettings = seeded;
        // The handler does not compare: writing the covenant the seed already
        // holds still stamps, saves and triggers.
        Write("same_id", seeded, oldCovenant);

        // The two-block packet: one event per block, each a full handler run —
        // its own save and trigger — and the last id wins.
        seeded = SeededCovenant(oldCovenant);
        world.Scene.RegionInfo.RegionSettings = seeded;
        Write("twice_first", seeded, newCovenant);
        Write("twice_second", seeded, thirdCovenant);
    }

    /// The (260) case's composed conversion: `new
    /// UUID(Utils.BytesToString(block.Parameter))`
    /// (`LLClientView.cs` 11142), with no `Split` between the two. The rows
    /// run the composition on the pin's own assemblies, so the decode, the
    /// leading-space skip, the read-the-head rule and the FormatException
    /// escape are the library's own, measured together. They mirror the
    /// `terrain260 uuid` rows, which run the constructor alone on the field
    /// the terrain walk split out.
    static void CovenantUuidCases(List<string> cases)
    {
        var byteCases = new (string Label, byte[] Bytes)[]
        {
            ("hyphenated", "b8d3965a-ad78-bf43-699b-bff8eca6c975"u8.ToArray()),
            ("plain", "b8d3965aad78bf43699bbff8eca6c975"u8.ToArray()),
            ("leading_space", "  b8d3965a-ad78-bf43-699b-bff8eca6c975"u8.ToArray()),
            ("trailing_tail", "b8d3965a-ad78-bf43-699b-bff8eca6c975tail"u8.ToArray()),
            ("trailing_nul", "b8d3965a-ad78-bf43-699b-bff8eca6c975\0"u8.ToArray()),
            ("bad_hex", "b8d3965z-ad78-bf43-699b-bff8eca6c975"u8.ToArray()),
            ("bad_hyphen", "b8d3965a-ad78bf43-bf43-699b-bff8eca6c97"u8.ToArray()),
            ("short_31", "b8d3965aad78bf43699bbff8eca6c97"u8.ToArray()),
            ("embedded_nul", "b8d3965a\0ad78-bf43-699b-bff8eca6c975"u8.ToArray()),
            ("empty", Array.Empty<byte>()),
            ("invalid_utf8", new byte[] { 0xff, 0xfe, 0x41 }),
        };
        foreach (var (label, bytes) in byteCases)
        {
            cases.Add($"covenant260 uuid [{label}] -> {Safe(() =>
                new UUID(Utils.BytesToString(bytes)).ToString())}");
        }
    }

    static void CovenantReplyCases(List<string> cases, World world)
    {
        // The handler row: the real `HandleEstateCovenantRequest`
        // (1922-1924) on the real scene, its client a proxy that records the
        // one id the handler passes and refuses every other member of the
        // interface, so a handler that read another field — or touched the
        // client at all beyond the call — fails the row loudly.
        MethodInfo handler = typeof(EstateManagementModule).GetMethod(
            "HandleEstateCovenantRequest", BindingFlags.NonPublic | BindingFlags.Instance);
        if (handler == null)
        {
            throw new InvalidOperationException("HandleEstateCovenantRequest was not found");
        }
        var seenCovenant = UUID.Parse("00000000-0000-0000-0000-0000000000d4");
        world.Scene.RegionInfo.RegionSettings = SeededCovenant(seenCovenant);
        IClientAPI client = DispatchProxy.Create<IClientAPI, CovenantRecorder>();
        string passed;
        try
        {
            handler.Invoke(world.Estate, new object?[] { client });
            passed = ((CovenantRecorder)(object)client).Seen?.ToString() ?? "none";
        }
        catch (Exception error)
        {
            passed =
                $"EX:{(error is TargetInvocationException inner ? inner.InnerException : error)?.GetType().Name}";
        }
        cases.Add($"covenantreply handler seed=d4 -> passed={passed}");

        // The packet rows: the encoding `SendEstateCovenantInformation`
        // (6679-6689) produces for each field shape, the whole `ToBytes()`
        // header included. The header is the packet class's own: reliable,
        // not zero-coded, Low 204, sequence 0 — Ferroan's circuit writes its
        // own sequence and the same flags.
        void Reply(string name, UUID covenant, int stamp, UUID owner, string estateName)
        {
            var packet = new OpenMetaverse.Packets.EstateCovenantReplyPacket();
            packet.Data.CovenantID = covenant;
            // 6685's own cast, run by the runtime: `(uint)` of the int field.
            packet.Data.CovenantTimestamp = (uint)stamp;
            // 6687's own conversion: the UTF-8 text plus one NUL, uncapped.
            packet.Data.EstateName = Utils.StringToBytes(estateName);
            packet.Data.EstateOwnerID = owner;
            cases.Add(
                $"covenantreply {name} -> {Convert.ToHexString(packet.ToBytes()).ToLowerInvariant()}");
        }

        UUID owner = OwnerId;
        Reply("default", UUID.Parse("00000000-0000-0000-0000-0000000000d2"), 1234567, owner, "My Estate");
        // 6685's cast of a negative stamp: the two's-complement word.
        Reply("negative_stamp", UUID.Parse("00000000-0000-0000-0000-0000000000d2"), -1, owner, "My Estate");
        Reply("zero_fields", UUID.Zero, 0, UUID.Zero, "");
        // The empty name: `StringToBytes` answers the empty array, so the
        // length byte is 0 and no name bytes follow (6687).
        Reply("empty_name", UUID.Parse("00000000-0000-0000-0000-0000000000d2"), 1234567, owner, "");
        // Multi-byte text: the length counts UTF-8 bytes, not characters.
        Reply("wide_name", UUID.Parse("00000000-0000-0000-0000-0000000000d2"), 1234567, owner, "éü");
        // The one-byte length's edges (TB298's shape at this call site): 254
        // text bytes plus the NUL is 255 and the length byte holds it; 255
        // text bytes plus the NUL is 256 and the length byte wraps to 0 while
        // the data does not; 300 is TB354's captured shape again.
        Reply("name_254", UUID.Parse("00000000-0000-0000-0000-0000000000d2"), 1234567, owner,
            new string('n', 254));
        Reply("name_255", UUID.Parse("00000000-0000-0000-0000-0000000000d2"), 1234567, owner,
            new string('n', 255));
        Reply("name_300", UUID.Parse("00000000-0000-0000-0000-0000000000d2"), 1234567, owner,
            new string('n', 300));
        // An embedded NUL: the one-argument overload does not stop at it, so
        // the text runs to the end and one NUL is appended (TB298's second
        // stricter place, recorded here as the pin does it).
        Reply("nul_name", UUID.Parse("00000000-0000-0000-0000-0000000000d2"), 1234567, owner, "ab\0cd");
    }

    /// Q717 (P5.13g): the viewer-visible region-info block, from the pin's
    /// own sender. `SendRegionInfoPacketToAll` (2202-2210) calls
    /// `HandleRegionInfoRequest` (1894-1920) for every client, which builds
    /// `RegionInfoForEstateMenuArgs` — `regionFlags` from
    /// `EstateManagementModule.GetRegionFlags` (134-191), the rest from the
    /// scene's settings, estate and config — and hands it to
    /// `IClientAPI.SendRegionInfoToEstateMenu`, which
    /// `LLClientView.SendRegionInfoToEstateMenu` (6635-6677) writes into the
    /// `RegionInfo` packet. A capturing client records those args, so every
    /// line below is the pin's own viewer observation and not a
    /// transcription. Q616a recorded the gap these close: the flags word and
    /// the argument mapping were settled by reading the pin, with no oracle
    /// run (docs/found/Q616a.md entry 10).
    ///
    /// The reopen rows judge a store against these lines: a viewer write or a
    /// pinned write, the same store reopened, and the viewer's block must be
    /// the block these lines carry for the same field values.
    static void FlagsCases(List<string> cases, World world)
    {
        // The scene's own estate object, restored at the end so the group
        // leaves the harness as the World built it.
        EstateSettings sceneEstate = world.Scene.RegionInfo.EstateSettings;

        void Case(string name, Action<RegionSettings> settings, Action<EstateSettings> estate)
        {
            world.Scene.RegionInfo.RegionSettings = new RegionSettings();
            world.Scene.RegionInfo.EstateSettings = new EstateSettings
            {
                EstateOwner = OwnerId,
                EstateManagers = new[] { ManagerId },
            };
            settings(world.Scene.RegionInfo.RegionSettings);
            estate?.Invoke(world.Scene.RegionInfo.EstateSettings);
            cases.Add($"flags {name} -> {Capture(world)}");
        }

        // The C# fresh initialisers: what a row-less region sends, the four
        // default-on bits (AllowLandJoinDivide, AllowVoice, AllowLandmark and
        // AllowSetHome) and nothing else.
        Case("fresh", _ => { }, null);

        // One settings condition at a time. The four fields whose C# default
        // already sets a bit are turned off, so each line's word carries that
        // flip and nothing else; `AllowLandResell` is the one inverted test
        // (144-145). `FixedSun` is commented out at 165-166 and has no case.
        Case("allow_damage", s => s.AllowDamage = true, null);
        Case("block_terraform", s => s.BlockTerraform = true, null);
        Case("allow_land_resell_false", s => s.AllowLandResell = false, null);
        Case("disable_collisions", s => s.DisableCollisions = true, null);
        Case("disable_scripts", s => s.DisableScripts = true, null);
        Case("disable_physics", s => s.DisablePhysics = true, null);
        Case("block_fly", s => s.BlockFly = true, null);
        Case("restrict_pushing", s => s.RestrictPushing = true, null);
        Case("allow_land_join_divide_false", s => s.AllowLandJoinDivide = false, null);
        Case("block_show_in_search", s => s.BlockShowInSearch = true, null);
        Case("casino", s => s.Casino = true, null);
        Case("god_block_search", s => s.GodBlockSearch = true, null);
        Case("sandbox", s => s.Sandbox = true, null);

        // The six estate conditions, one at a time. Three default on and are
        // turned off; three default off and are turned on.
        Case("allow_voice_false", _ => { }, e => e.AllowVoice = false);
        Case("allow_landmark_false", _ => { }, e => e.AllowLandmark = false);
        Case("allow_set_home_false", _ => { }, e => e.AllowSetHome = false);
        Case("block_dwell", _ => { }, e => e.BlockDwell = true);
        Case("reset_home_on_teleport", _ => { }, e => e.ResetHomeOnTeleport = true);
        Case("allow_environment_override", _ => { }, e => e.AllowEnvironmentOverride = true);

        // All nineteen conditions together, the settings in their
        // flag-setting orientation.
        Case(
            "every_condition",
            s =>
            {
                s.AllowDamage = true;
                s.BlockTerraform = true;
                s.AllowLandResell = false;
                s.DisableCollisions = true;
                s.DisableScripts = true;
                s.DisablePhysics = true;
                s.BlockFly = true;
                s.RestrictPushing = true;
                s.AllowLandJoinDivide = true;
                s.BlockShowInSearch = true;
                s.GodBlockSearch = true;
                s.Casino = true;
                s.Sandbox = true;
            },
            e =>
            {
                e.AllowVoice = true;
                e.AllowLandmark = true;
                e.AllowSetHome = true;
                e.BlockDwell = true;
                e.ResetHomeOnTeleport = true;
                e.AllowEnvironmentOverride = true;
            });

        // The settings the `cap full` row's write leaves (its snapshot: the
        // ten fields after `SetRegionInfobyCap` on a fresh object). This line
        // is the pin's block for that row's result; the direction-A reopen
        // test writes the same ten keys with the agent limit moved off the
        // fresh default and reads the `cap_write_alt` line below.
        Case(
            "cap_write",
            s =>
            {
                s.BlockTerraform = true;
                s.BlockFly = true;
                s.AllowDamage = true;
                s.AllowLandResell = false;
                s.AgentLimit = 40;
                s.ObjectBonus = 1.5;
                s.Maturity = 1;
                s.RestrictPushing = true;
                s.AllowLandJoinDivide = true;
                s.BlockShowInSearch = true;
            },
            null);

        // The direction-A reopen test's own write: the cap's full map's ten
        // values with the agent limit at 55, off the fresh default's 40, so a
        // save that drops the key reddens the test's dump and packet compares
        // instead of matching the default row a dropped write leaves behind.
        Case(
            "cap_write_alt",
            s =>
            {
                s.BlockTerraform = true;
                s.BlockFly = true;
                s.AllowDamage = true;
                s.AllowLandResell = false;
                s.AgentLimit = 55;
                s.ObjectBonus = 1.5;
                s.Maturity = 1;
                s.RestrictPushing = true;
                s.AllowLandJoinDivide = true;
                s.BlockShowInSearch = true;
            },
            null);

        // The packet-visible fields of the regionstore oracle's settings
        // decoy (tools/regionstore-oracle `DecoySettings`, the Q225 writer's
        // own decoy): every settable field off the fresh defaults. The
        // direction-B reopen test has the pin store that decoy and reopens
        // the row Ferroan reads; this line is the pin's block for it. The
        // decoy's textures, elevations, spawns and covenant are not packet
        // fields and Q225's cell compare already carries them.
        Case("reopen_decoy", s =>
        {
            s.BlockTerraform = true;
            s.BlockFly = true;
            s.AllowDamage = true;
            s.RestrictPushing = true;
            s.AllowLandResell = false;
            s.AllowLandJoinDivide = false;
            s.BlockShowInSearch = true;
            s.AgentLimit = 23;
            s.ObjectBonus = 3.5;
            s.Maturity = 18;
            s.DisableScripts = true;
            s.DisableCollisions = true;
            s.DisablePhysics = true;
            s.WaterHeight = 52.5;
            s.TerrainRaiseLimit = 150;
            s.TerrainLowerLimit = -150;
            s.Sandbox = true;
            s.GodBlockSearch = true;
            s.Casino = true;
        }, null);

        world.Scene.RegionInfo.RegionSettings = new RegionSettings();
        world.Scene.RegionInfo.EstateSettings = sceneEstate;
    }

    /// The pin's `HandleRegionInfoRequest` (1894-1920) through a capturing
    /// client: the `RegionInfoForEstateMenuArgs` it hands
    /// `SendRegionInfoToEstateMenu`, in the pin's field order, floats in the
    /// invariant culture with the round-trip format the `cap` snapshot uses.
    static string Capture(World world)
    {
        RegionInfoForEstateMenuArgs captured = null;
        IClientAPI client = InputProxy.For<IClientAPI>((method, arguments) =>
        {
            if (method == "SendRegionInfoToEstateMenu")
            {
                captured = (RegionInfoForEstateMenuArgs)arguments[0];
                return null;
            }
            throw new InvalidOperationException($"unexpected client call {method}");
        });
        world.Estate.HandleRegionInfoRequest(client);
        if (captured is null)
        {
            throw new InvalidOperationException("HandleRegionInfoRequest sent no packet");
        }
        RegionInfoForEstateMenuArgs args = captured;
        string Real(float value) => value.ToString("R", CultureInfo.InvariantCulture);
        return $"regionFlags={args.regionFlags} simAccess={args.simAccess} " +
            $"maxAgents={args.maxAgents} objectBonusFactor={Real(args.objectBonusFactor)} " +
            $"waterHeight={Real(args.waterHeight)} " +
            $"terrainRaiseLimit={Real(args.terrainRaiseLimit)} " +
            $"terrainLowerLimit={Real(args.terrainLowerLimit)} " +
            $"billableFactor={Real(args.billableFactor)} estateID={args.estateID} " +
            $"parentEstateID={args.parentEstateID} pricePerMeter={args.pricePerMeter} " +
            $"redirectGridX={args.redirectGridX} redirectGridY={args.redirectGridY} " +
            $"useEstateSun={args.useEstateSun} sunHour={Real(args.sunHour)} " +
            $"simName={args.simName} regionType={args.regionType} " +
            $"AgentCapacity={args.AgentCapacity} ObjectsCapacity={args.ObjectsCapacity}";
    }

    /// Q621 (P5.18a): the two viewer terrain writes, the pin's own
    /// `EstateManagementModule.SetEstateTerrainBaseTexture` (635-683) and
    /// `SetEstateTerrainTextureHeights` (686-712), on a fresh seeded
    /// `RegionSettings` per case. The scene has no clients, so each call's
    /// `Save()`, `TriggerRegionInfoChange()` and `sendRegionHandshakeToAll()`
    /// are the no-ops they are on a region no viewer has joined and the
    /// snapshot below is the whole observable.
    static void TerrainCases(List<string> cases, World world)
    {
        void Set(string name, IClientAPI client, int level, UUID texture)
        {
            var settings = TerrainSeed();
            world.Scene.RegionInfo.RegionSettings = settings;
            cases.Add($"terrain260 set {name} -> {Safe(() =>
            {
                world.Estate.SetEstateTerrainBaseTexture(client, level, texture);
                return TerrainSnapshot(settings);
            })}");
        }

        void Heights(string name, int corner, float low, float high)
        {
            var settings = TerrainSeed();
            world.Scene.RegionInfo.RegionSettings = settings;
            cases.Add($"terrain260 heights {name} -> {Safe(() =>
            {
                world.Estate.SetEstateTerrainTextureHeights(null, corner, low, high);
                return TerrainSnapshot(settings);
            })}");
        }

        UUID Texture(int n) => UUID.Parse($"00000000-0000-0000-0000-0000000000{n:D2}");

        // 642-658 and 662-678: level 0 to 3 are the four corners of the set
        // the viewer flag chose, and the `default: return;` at 656-657 and
        // 676-677 leaves the settings and the tail alone.
        Set("classic_null_level0", null, 0, Texture(1));
        Set("classic_null_level1", null, 1, Texture(2));
        Set("classic_null_level2", null, 2, Texture(3));
        Set("classic_null_level3", null, 3, Texture(4));
        Set("classic_null_level4", null, 4, Texture(1));
        Set("classic_null_level_negative", null, -1, Texture(1));
        Set("classic_null_level_max", null, int.MaxValue, Texture(1));
        // 637-638: the zero id is the first statement, so it returns before
        // the corner is read and before the tail runs.
        Set("classic_null_zero_level0", null, 0, UUID.Zero);
        Set("classic_null_zero_level9", null, 9, UUID.Zero);
        // 640: the flag is `(remoteClient.ViewerFlags & ViewerFlags.TPBR) != 0`
        // and TPBR is 0x20000 (IClientAPI.cs 603-612).
        Set("pbr_level0", Viewer(0x20000), 0, Texture(1));
        Set("pbr_level1", Viewer(0x20000), 1, Texture(2));
        Set("pbr_level2", Viewer(0x20000), 2, Texture(3));
        Set("pbr_level3", Viewer(0x20000), 3, Texture(4));
        Set("pbr_level4", Viewer(0x20000), 4, Texture(1));
        Set("pbr_zero", Viewer(0x20000), 0, UUID.Zero);
        // The other bits the word carries, and the word without TPBR: neither
        // selects the PBR set. `SentTPBR` (0x40000) is the bit
        // `SendRegionHandshake` sets when it sends the PBR set (982), so a row
        // carrying it alone proves the predicate reads TPBR and no other bit.
        Set("pbr_with_every_bit", Viewer(0x7F000), 2, Texture(3));
        Set("no_pbr_sent_only", Viewer(0x40000), 2, Texture(3));
        Set("no_pbr_zero_word", Viewer(0), 2, Texture(3));
        Set("no_pbr_pbr_bit_only", Viewer(0x10000), 2, Texture(3));

        // 688-708: corner 0 is SW, 1 NW, 2 SE and 3 NE, in both the
        // Elevation1 and the Elevation2 field, and the `default: return;`
        // leaves the settings alone. The method clamps nothing itself; the
        // elevation properties do (RegionSettings.cs 286-339).
        Heights("corner0", 0, 11.5f, 61.25f);
        Heights("corner1", 1, -20.0f, 80.0f);
        Heights("corner2", 2, 0.0f, 0.0f);
        Heights("corner3", 3, 12.0f, -3.5f);
        Heights("corner4", 4, 1.0f, 2.0f);
        Heights("corner_negative", -1, 1.0f, 2.0f);
        Heights("corner_max", int.MaxValue, 1.0f, 2.0f);
        // The two clamps: MinTerrainHeightmap -100 and MaxTerrainHeightmap
        // 4000 (Constants.cs 60-61).
        Heights("low_below", 0, -5000.0f, 10.0f);
        Heights("low_above", 0, 5000.0f, 10.0f);
        Heights("high_below", 1, 10.0f, -5000.0f);
        Heights("high_above", 1, 10.0f, 9.0e8f);
        Heights("low_at_bounds", 2, -100.0f, 4000.0f);
        Heights("order_not_checked", 3, 90.0f, 10.0f);
        // A non-finite value the property's clamp has to rank. The (260) path
        // can produce one: `Convert.ToSingle` under Float | AllowThousands
        // takes the culture's `nan` symbol word and saturates past the `float`
        // range, which the `terrain260 single` rows `[NaN]` and `[1e400]`
        // measure, so a field of `nan` or `1e400` reaches the property here.
        // These two rows are the property's own answer, which `clamp_csharp`
        // already models for the settings load.
        Heights("low_nan", 0, float.NaN, 10.0f);
        Heights("high_infinite", 1, 10.0f, float.PositiveInfinity);
    }

    /// An `IClientAPI` whose `ViewerFlags` word the case sets, so the pin's
    /// `(remoteClient.ViewerFlags & ViewerFlags.TPBR) != 0` (640) reads a real
    /// `LLClientView` property (352) rather than a transcription. The instance
    /// is created without its constructor, which needs a socket, a scene and a
    /// circuit code; the one backing field the method under test reads is set
    /// and every other member stays at its default, which nothing in the
    /// path touches. `null` is the other client the pin passes (330-332), and
    /// the method's `remoteClient is not null` guard makes that the classic
    /// branch.
    static IClientAPI Viewer(uint flags)
    {
        const string Name = "OpenSim.Region.ClientStack.LindenUDP.LLClientView";
        Type type = typeof(OpenSim.Region.ClientStack.LindenUDP.LLClientView);
        if (type.FullName != Name)
        {
            throw new InvalidOperationException($"{Name} is not the loaded client stack");
        }
        var view = System.Runtime.CompilerServices.RuntimeHelpers.GetUninitializedObject(type);
        PropertyInfo property = type.GetProperty("ViewerFlags");
        if (property == null)
        {
            throw new InvalidOperationException("LLClientView has no ViewerFlags property");
        }
        MethodInfo setter = property.GetSetMethod(nonPublic: true);
        if (setter == null)
        {
            throw new InvalidOperationException("LLClientView.ViewerFlags has no private setter");
        }
        setter.Invoke(view, new object[] { Enum.ToObject(property.PropertyType, flags) });
        return (IClientAPI)view;
    }

    /// A seeded `RegionSettings`: the four classic ids, the four PBR ids and
    /// the eight elevations each distinct, so a snapshot names the one field a
    /// write moved. A fresh `RegionSettings` starts every terrain id at zero
    /// (225-282), which a snapshot could not tell apart from a write that
    /// assigned nothing.
    static RegionSettings TerrainSeed()
    {
        var settings = new RegionSettings();
        settings.TerrainTexture1 = UUID.Parse("00000000-0000-0000-0000-0000000000b1");
        settings.TerrainTexture2 = UUID.Parse("00000000-0000-0000-0000-0000000000b2");
        settings.TerrainTexture3 = UUID.Parse("00000000-0000-0000-0000-0000000000b3");
        settings.TerrainTexture4 = UUID.Parse("00000000-0000-0000-0000-0000000000b4");
        settings.TerrainPBR1 = UUID.Parse("00000000-0000-0000-0000-0000000000c1");
        settings.TerrainPBR2 = UUID.Parse("00000000-0000-0000-0000-0000000000c2");
        settings.TerrainPBR3 = UUID.Parse("00000000-0000-0000-0000-0000000000c3");
        settings.TerrainPBR4 = UUID.Parse("00000000-0000-0000-0000-0000000000c4");
        settings.Elevation1SW = 11;
        settings.Elevation1NW = 12;
        settings.Elevation1SE = 13;
        settings.Elevation1NE = 14;
        settings.Elevation2SW = 21;
        settings.Elevation2NW = 22;
        settings.Elevation2SE = 23;
        settings.Elevation2NE = 24;
        return settings;
    }

    /// The sixteen fields the two writes move, in the pin's declaration order,
    /// with the invariant culture for the doubles.
    static string TerrainSnapshot(RegionSettings settings)
    {
        string Height(double value) => value.ToString("R", CultureInfo.InvariantCulture);
        return $"texture=[{settings.TerrainTexture1} {settings.TerrainTexture2} " +
            $"{settings.TerrainTexture3} {settings.TerrainTexture4}] " +
            $"pbr=[{settings.TerrainPBR1} {settings.TerrainPBR2} " +
            $"{settings.TerrainPBR3} {settings.TerrainPBR4}] " +
            $"elev1=[{Height(settings.Elevation1SW)} {Height(settings.Elevation1NW)} " +
            $"{Height(settings.Elevation1SE)} {Height(settings.Elevation1NE)}] " +
            $"elev2=[{Height(settings.Elevation2SW)} {Height(settings.Elevation2NW)} " +
            $"{Height(settings.Elevation2SE)} {Height(settings.Elevation2NE)}]";
    }

    /// Q621: the conversions the two (260) cases run on each parameter block
    /// (`LLClientView.cs` 11056-11073 and 11074-11091) — the field split, the
    /// corner's `Convert.ToInt16`, the two heights' `Convert.ToSingle` under
    /// the pin's own `Culture.NumberFormatInfo`, and the texture's
    /// `new UUID(string)`. Every row runs the pin's own assembly; Ferroan's
    /// decoder mirrors the grammar.
    static void TerrainConvertCases(List<string> cases)
    {
        // 11084-11085 pass `Culture.NumberFormatInfo`, which is
        // `new CultureInfo("en-US", false).NumberFormat` (`Culture.cs` 84-89):
        // the framework's own object. `GetCultureInfo` takes user overrides, so
        // re-deriving the provider would measure these rows against whatever
        // the running host's locale settings say rather than against what the
        // pin passes. The file's other two groups predate this row and still
        // re-derive stock en-US; they are not this row's to change.
        var numberFormat = OpenSim.Framework.Culture.NumberFormatInfo;
        string Label(string s) => s
            .Replace("\\", "\\\\")
            .Replace("\t", "\\t")
            .Replace("\n", "\\n")
            .Replace("\r", "\\r")
            .Replace("\0", "\\0")
            .Replace("\u000B", "\\u000B")
            .Replace("\u000C", "\\u000C")
            .Replace("\u0085", "\\u0085")
            .Replace("\u00A0", "\\u00A0")
            .Replace("\u2003", "\\u2003")
            .Replace("\u3000", "\\u3000");

        // The split the handler runs: `s.Split(' ')` keeps every empty field,
        // so `"0  1"` is three and the case is skipped, and `" 0 1"` is three
        // with an empty first field whose conversion throws.
        foreach (var s in new[]
        {
            "0 b8d3965aad78bf43699bbff8eca6c975",
            "0  1", " 0 1", "0", "0 1 2", "",
        })
        {
            string[] fields = s.Split(' ');
            cases.Add($"terrain260 split [{Label(s)}] -> {fields.Length}" +
                string.Concat(fields.Select((field, index) => $" [{index}]\"{Label(field)}\"")));
        }

        // The corner: `Convert.ToInt16(splitField[0])`, the single-argument
        // culture conversion, the same form parameter 6 of `setregioninfo`
        // runs (11037).
        foreach (var s in new[]
        {
            "0", "1", "2", "3", "4", "-1", "007", " 1 ", "\t2", "+2", "1.0",
            "2.0", "32767", "32768", "-32768", "-32769", "two", "", " ", "5-",
            "1,000", "0x10", "\u00A01", "\u2003 2",
        })
        {
            cases.Add($"terrain260 corner [{Label(s)}] -> {Safe(() =>
                Convert.ToInt16(s).ToString(CultureInfo.InvariantCulture))}");
        }

        // The two heights: `Convert.ToSingle(splitField[n],
        // Culture.NumberFormatInfo)` (11084-11085), which is
        // `NumberStyles.Float | AllowThousands` under en-US and then a cast to
        // `float`. The trailing sign, the group commas, the exponent, the
        // overflow to infinity and the symbol words are the rows that decide
        // Ferroan's grammar.
        foreach (var s in new[]
        {
            "0", "10.5", "-3.25", "1e2", "1E2", "1e-2", "1,000", "1,00", ",100",
            " 5 ", "\t5", "5-", "-5-", "+5", "NaN", "nan", "Infinity", "inf",
            "-Infinity", "1e400", "-1e400", "", " ", "abc", "0x10", "1.5.5",
            "1.0000000000000000000000000000001", "3.4028236e38", "3.4028237e38",
            "\u00A05", "5\u2003", "\u30005",
            // The culture's symbol words on the path `textureheights` runs.
            // The `coerce real String` rows above measure them for the OSD
            // coercion, not for `Convert.ToSingle`, and Ferroan's
            // `parse_symbol_word` carries the retry over from that grammar, so
            // these rows decide whether the retry belongs on this path at all.
            "\u221E", "-\u221E", "+\u221E", "\u221E\u221E",
            "\u00A0NaN", "NaN\u3000", "\u00A0-nan", "-\u00A0nan",
        })
        {
            cases.Add($"terrain260 single [{Label(s)}] -> {Safe(() =>
                Convert.ToSingle(s, numberFormat)
                    .ToString("R", CultureInfo.InvariantCulture))}");
        }

        // The texture id: `new(splitField[1])`, the OpenMetaverse constructor,
        // which reads its head and ignores what follows. The spellings are the
        // ones `fixtures/xmlrpc/literals.json` records for the same
        // constructor, plus the shapes a viewer's panel can produce.
        foreach (var s in new[]
        {
            "b8d3965aad78bf43699bbff8eca6c975",
            "B8D3965A-AD78-BF43-699B-BFF8ECA6C975",
            "b8d3965a-ad78-bf43-699b-bff8eca6c975",
            "00000000-0000-0000-0000-000000000000",
            "00000000000000000000000000000000",
            " b8d3965aad78bf43699bbff8eca6c975",
            "b8d3965aad78bf43699bbff8eca6c975 trailing",
            "b8d3965aad78bf43699bbff8eca6c97",
            "b8d3965aad78bf43699bbff8eca6c9755",
            "{b8d3965a-ad78-bf43-699b-bff8eca6c975}",
            "urn:uuid:b8d3965a-ad78-bf43-699b-bff8eca6c975",
            "b8d3965a-ad78 bf43-699b-bff8eca6c975",
            "zzd3965aad78bf43699bbff8eca6c975",
            "",
            " ",
            "not a uuid",
        })
        {
            cases.Add($"terrain260 uuid [{Label(s)}] -> {Safe(() => new UUID(s).ToString())}");
        }
    }

    /// The estate debug request (Q741): the private
    /// `HandleEstateDebugRegionRequest` (`EstateManagementModule.cs`
    /// 1633-1656) on the pin's own scene, with the commands module absent,
    /// present and recording. Every row carries the three stored flags and
    /// both scene values before and after, so a request that stored one flag
    /// under another name, moved `ScriptsEnabled` with the wrong flag, or
    /// changed `PhysicsEnabled` without the module cannot match. The six
    /// inputs cover each flag alone and the three together: the mapping from
    /// parameter to field is the rows', not the source's.
    static void DebugCases(List<string> cases)
    {
        MethodInfo method = typeof(EstateManagementModule).GetMethod(
            "HandleEstateDebugRegionRequest", BindingFlags.NonPublic | BindingFlags.Instance);
        if (method == null)
        {
            throw new InvalidOperationException("HandleEstateDebugRegionRequest was not found");
        }

        var absent = new DebugScene("DebugAbsent", DebugAbsentRegion, null);
        var commands = new DebugScene("DebugCommands", DebugCommandsRegion, new SceneCommandsModule());
        var recording = new RecordingCommands();
        var options = new DebugScene("DebugOptions", DebugOptionsRegion, recording);
        cases.Add(
            $"debug module absent -> {absent.Scene.RequestModuleInterface<ISceneCommandsModule>() is null}");
        cases.Add(
            $"debug module present -> {commands.Scene.RequestModuleInterface<ISceneCommandsModule>() is not null}");

        // The delegate's first two arguments are unused by the handler's body
        // (1637-1656 reads neither); the client and the sender are the pin's
        // own call site's shapes at LLClientView.cs 11211-11212.
        void Run(
            DebugScene world,
            string label,
            bool disableScripts,
            bool disableCollisions,
            bool disablePhysics)
        {
            // A known start for both scene values and the stored row, so no
            // row depends on the case before it.
            world.Scene.ScriptsEnabled = true;
            world.Scene.PhysicsEnabled = true;
            world.Scene.RegionInfo.RegionSettings = new RegionSettings();
            bool scriptsBefore = world.Scene.ScriptsEnabled;
            bool physicsBefore = world.Scene.PhysicsEnabled;
            string outcome;
            try
            {
                method.Invoke(world.Estate, new object[]
                {
                    null, UUID.Zero, OwnerId, disableScripts, disableCollisions, disablePhysics,
                });
                RegionSettings settings = world.Scene.RegionInfo.RegionSettings;
                outcome =
                    $"disable_physics={settings.DisablePhysics} " +
                    $"disable_scripts={settings.DisableScripts} " +
                    $"disable_collisions={settings.DisableCollisions} " +
                    $"scripts_before={scriptsBefore} scripts_after={world.Scene.ScriptsEnabled} " +
                    $"physics_before={physicsBefore} physics_after={world.Scene.PhysicsEnabled}";
            }
            catch (Exception error)
            {
                outcome = $"EX:{(error is TargetInvocationException inner ? inner.InnerException : error)?.GetType().Name}";
            }
            cases.Add($"debug {label} -> {outcome}");
        }

        void Both(string label, bool scripts, bool collisions, bool physics)
        {
            Run(absent, $"{label} commands-absent", scripts, collisions, physics);
            Run(commands, $"{label} commands-present", scripts, collisions, physics);
        }

        Both("all-off", false, false, false);
        Both("scripts-only", true, false, false);
        Both("collisions-only", false, true, false);
        Both("physics-only", false, false, true);
        Both("scripts-and-physics", true, false, true);
        Both("all-on", true, true, true);

        // The options dictionary the handler builds for the module (1650-1655):
        // the three keys in the source's order and the `(!x).ToString()`
        // spelling, which is capitalised. The recording scene moves nothing,
        // so this is the dictionary alone.
        void Options(string label, bool scripts, bool collisions, bool physics)
        {
            options.Scene.ScriptsEnabled = true;
            options.Scene.PhysicsEnabled = true;
            options.Scene.RegionInfo.RegionSettings = new RegionSettings();
            int before = recording.Calls.Count;
            try
            {
                method.Invoke(options.Estate, new object[]
                {
                    null, UUID.Zero, OwnerId, scripts, collisions, physics,
                });
            }
            catch (Exception error)
            {
                cases.Add($"debug options {label} -> EX:{(error is TargetInvocationException inner ? inner.InnerException : error)?.GetType().Name}");
                return;
            }
            string recorded = recording.Calls.Count == before + 1
                ? recording.Calls[^1]
                : $"calls={recording.Calls.Count - before}";
            cases.Add($"debug options {label} -> {recorded}");
        }

        Options("scripts-and-physics", true, false, true);
        Options("all-off", false, false, false);
    }

    /// The pin's header sniff, on the forms it compares ordinally, on the
    /// pin's own serialized bodies, and on the fallbacks. Ferroan's
    /// parse_body mirrors the routing these lines record, and so does the
    /// saved-item offer's, which Q880 moved off XML alone onto the same
    /// dispatch (`SimpleOSDMapHandler.cs` 99 calls the `Stream` overload at
    /// `StructuredData.cs` 2429-2460, and the four arms below are its four).
    static void SniffCases(List<string> cases)
    {
        var map = new OSDMap();
        map["a"] = OSD.FromInteger(1);
        map["b"] = OSD.FromInteger(2);
        map["c"] = OSD.FromInteger(3);

        void Sniff(string name, byte[] body)
        {
            string outcome;
            try
            {
                OSD value = OSDParser.Deserialize(new MemoryStream(body));
                outcome = $"parsed={value.Type}";
            }
            catch (Exception error)
            {
                outcome = $"EX:{error.GetType().Name}";
            }
            cases.Add($"sniff {name} -> {outcome}");
        }

        void Header(string name, byte[] body, int take)
        {
            string text = Encoding.UTF8.GetString(body, 0, Math.Min(take, body.Length));
            cases.Add($"sniff-header {name} -> {text.Replace("\n", "\\n")}");
        }

        byte[] binary = OSDParser.SerializeLLSDBinary(map, true);
        byte[] binaryUnframed = OSDParser.SerializeLLSDBinary(map, false);
        byte[] notation = OSDParser.SerializeLLSDNotationToBytes(map, true);
        byte[] notationUnframed = OSDParser.SerializeLLSDNotationToBytes(map, false);
        Header("binary-framed", binary, 24);
        Header("notation-framed", notation, 24);

        Sniff("llsd-root", "<llsd><map><key>a</key><integer>1</integer></map></llsd>"u8.ToArray());
        Sniff("xml-decl", "<?xml version=\"1.0\"?>\n<llsd><map><key>a</key><integer>1</integer></map></llsd>"u8.ToArray());
        Sniff("llsd-xml-prolog", "<? llsd/xml?>\n<llsd><map><key>a</key><integer>1</integer></map></llsd>"u8.ToArray());
        Sniff("notation-framed", notation);
        Sniff("notation-unframed", notationUnframed);
        Sniff("notation-spaced-header", Splice("<? llsd/notation ?>\n", notationUnframed));
        Sniff("binary-framed", binary);
        Sniff("binary-unframed", binaryUnframed);
        Sniff("binary-spaced-header", Splice("<? llsd/binary ?>\n", binaryUnframed));
        Sniff("json", "{\"a\": 1, \"b\": 2, \"c\": 3}"u8.ToArray());
        // The fourth arm's other three shapes. The sniff frames none of them,
        // so all three reach LitJson, and LitJson does not read all three:
        // `{}` is a Map and `[1, 2, 3]` an Array, while `"a string"` raises a
        // `JsonException` inside `Deserialize` and never reaches the handler's
        // cast to `OSDMap` (`SimpleOSDMapHandler.cs` 99). The cast decides the
        // Array and the parse decides the string; both land in the handler's
        // `catch` at 101-105, which answers the same bare 400. `{}` is the one
        // a save offer answers: it casts, the item id reads as nothing, and
        // the delegate's own refusal goes out as a 200 rather than the bare
        // 400 an XML-only reader gives the same body.
        Sniff("json-empty-object", "{}"u8.ToArray());
        Sniff("json-list", "[1, 2, 3]"u8.ToArray());
        Sniff("json-bare-string", "\"a string\""u8.ToArray());
        Sniff("garbage", "not llsd at all"u8.ToArray());
        Sniff("short", "<lls"u8.ToArray());
        Sniff("upper-case", "<LLSD><map></map></LLSD>"u8.ToArray());
        Sniff("empty", Array.Empty<byte>());
        // Leading white space frames no reader either. The compare is over the
        // first fifteen bytes and carries no `StringComparison`, so a body
        // that opens with a space, a tab or a newline is XML and notation to
        // no arm and falls to LitJson, which skips the white space and reads
        // what is behind it. A viewer that indents its LLSD therefore has its
        // JSON read and its XML and notation refused.
        Sniff("leading-space-json", "  {\"a\": 1, \"b\": 2, \"c\": 3}"u8.ToArray());
        Sniff("leading-newline-xml", "\n<llsd><map><key>a</key><integer>1</integer></map></llsd>"u8.ToArray());
        Sniff("leading-tab-notation", Splice("\t", notationUnframed));
        // One byte. The window is fifteen and a shorter body is read as far as
        // it goes and then padded, so neither byte frames an arm; `{` is the
        // one a JSON reader would otherwise take for the start of an object.
        Sniff("one-byte-brace", "{"u8.ToArray());
        Sniff("one-byte-lt", "<"u8.ToArray());
        // The case the `Stream` overload does not compare in. It passes no
        // `StringComparison` to `StartsWith` (2445-2454), so the compare takes
        // .NET's own default, which the rows below measure to be
        // case-sensitive; the `byte[]` overload at 2395-2411 passes
        // `InvariantCultureIgnoreCase` and is not, and
        // `SimpleOSDMapHandler.Handle` 99 is a caller of the former.
        // `upper-case` above is the `<llsd>` half of the same fact.
        Sniff("upper-case-xml-decl", "<?XML VERSION=\"1.0\"?>\n<llsd><map><key>a</key><integer>1</integer></map></llsd>"u8.ToArray());
        Sniff("upper-case-notation-header", Splice("<? LLSD/NOTATION ?>\n", notationUnframed));
        Sniff("upper-case-binary-header", Splice("<? LLSD/BINARY ?>\n", binaryUnframed));
        // The notation header is the fifteen characters `<? llsd/notatio` and
        // no more, so the unspaced form a serializer would have to write for
        // it names no arm; `binary-framed` is the binary half of the same
        // fact, and `notation-spaced-header` the row that parses.
        Sniff("notation-unspaced-header", Splice("<?llsd/notation?>\n", notationUnframed));

        static byte[] Splice(string header, byte[] payload)
        {
            var bytes = new List<byte>(Encoding.UTF8.GetByteCount(header) + payload.Length);
            bytes.AddRange(Encoding.UTF8.GetBytes(header));
            bytes.AddRange(payload);
            return bytes.ToArray();
        }
    }
    /// The nineteen args `HandleRegionInfoRequest` assigns, in the order
    /// `RegionInfoForEstateMenuArgs.cs` 30-50 declares them, the invariant
    /// culture on the five floats, and `regionFlags` in decimal as the `uint`
    /// it is. `simName` and `regionType` are the pin's own strings: the packet
    /// cuts them at `LLClientView.cs` 6656 and 6663.
    static string SnapshotArgs(RegionInfoForEstateMenuArgs a) =>
        $"billable_factor={Float(a.billableFactor)} estate_id={a.estateID} " +
        $"max_agents={a.maxAgents} object_bonus_factor={Float(a.objectBonusFactor)} " +
        $"parent_estate_id={a.parentEstateID} price_per_meter={a.pricePerMeter} " +
        $"redirect_grid_x={a.redirectGridX} redirect_grid_y={a.redirectGridY} " +
        $"region_flags={a.regionFlags} sim_access={a.simAccess} sun_hour={Float(a.sunHour)} " +
        $"terrain_lower_limit={Float(a.terrainLowerLimit)} " +
        $"terrain_raise_limit={Float(a.terrainRaiseLimit)} use_estate_sun={a.useEstateSun} " +
        $"water_height={Float(a.waterHeight)} sim_name={a.simName} region_type={a.regionType} " +
        $"agent_capacity={a.AgentCapacity} objects_capacity={a.ObjectsCapacity} " +
        $"sim_bytes={Hex(Utils.StringToBytes(a.simName))} " +
        $"product_bytes={Hex(Util.StringToBytes256(a.regionType))}";

    static string Float(float value) => value.ToString("R", CultureInfo.InvariantCulture);

    /// The two text conversions the packet performs, as lowercase hex:
    /// `Utils.StringToBytes` for `RegionInfo.SimName` (`LLClientView.cs` 6656,
    /// the one-argument overload in the `UtopiaSkye.OpenMetaverse` assembly the
    /// pin links, which counts the whole UTF-8 text and appends a NUL with no
    /// length limit) and `Util.StringToBytes256` for `RegionInfo2.ProductName`
    /// (6663, `Util.cs` 2880-2883, which is `Utils.StringToBytes(str, 255)`).
    /// Recording the pin's own bytes is what lets the Rust side compare the
    /// packet's two text fields against the reference instead of against
    /// Ferroan's own cut of them.
    static string Hex(byte[] bytes) =>
        bytes.Length == 0 ? "-" : Convert.ToHexString(bytes).ToLowerInvariant();

    /// Q714 (P5.13b), the Region tab's read: the pin's own
    /// `EstateManagementModule.HandleRegionInfoRequest` (1894-1920), reached
    /// the way a `RequestRegionInfo` packet reaches it. That packet's handler
    /// (`LLClientView.cs` 11352-11356) invokes `OnRegionInfoRequest`, which
    /// `EventManager_OnNewClient` binds to this method at 2355, and the method
    /// builds one `RegionInfoForEstateMenuArgs` from `Scene.RegionInfo` and
    /// hands it to the client. Every value below is therefore the pin's own
    /// assignment from the pin's own scene object: a Ferroan model that reads
    /// a different setting, reads one the handler does not read, or drops a
    /// field differs here.
    ///
    /// The handler reads no permission, so there is no gate row: that absence
    /// is the observation, and Q715's `getinfo` is the row that has one
    /// (`LLClientView.cs` 11025). `GetRegionFlags` (134-191) contributes
    /// `regionFlags`, and each of its nineteen conditions is flipped once from
    /// the fresh defaults so a bit is attributable to the field that sets it.
    /// `FixedSun` is commented out at 165-166 and the `estate-fixed_sun` row
    /// is vacuous by the pin's own construction: the estate field's setter
    /// hard-codes `m_FixedSun = false` (`EstateSettings.cs` 126-131), so the
    /// seed cannot make it true, and the commented-out condition reads
    /// `Scene.RegionInfo.RegionSettings.FixedSun` (`RegionSettings.cs`
    /// 397-401), whose getter always answers false. The row records the same
    /// no-`SunFixed`-bit word `fresh` does.
    ///
    /// The scene has no clients, so the args are the whole observable: they are
    /// what `SendRegionInfoToEstateMenu` (6635-6677) turns into the packet, and
    /// the packet's own encoding is pinned separately by
    /// `fixtures/oracle/packet/RegionInfo.bin`.
    static void RequestCases(List<string> cases, World world)
    {
        var client = DispatchProxy.Create<IClientAPI, RegionInfoCapture>();
        var capture = (RegionInfoCapture)(object)client;

        void Request(string name)
        {
            capture.Calls = 0;
            capture.Args = null;
            capture.Other = null;
            string outcome;
            try
            {
                world.Estate.HandleRegionInfoRequest(client);
                outcome = capture.Args is null
                    ? $"calls={capture.Calls} args=none"
                    : $"calls={capture.Calls} other={capture.Other ?? "-"} {SnapshotArgs(capture.Args)}";
            }
            catch (Exception error)
            {
                outcome = $"EX:{error.GetType().Name}";
            }
            cases.Add($"request {name} -> {outcome}");
        }

        // One fresh pair per case, so every row isolates the field it names.
        void Seed(Action<RegionSettings> settings, Action<EstateSettings> estate)
        {
            world.Scene.RegionInfo.RegionSettings = new RegionSettings();
            world.Scene.RegionInfo.EstateSettings = new EstateSettings();
            settings(world.Scene.RegionInfo.RegionSettings);
            estate(world.Scene.RegionInfo.EstateSettings);
        }

        void Nothing(RegionSettings settings) { }

        void NothingEstate(EstateSettings estate) { }

        Request("fresh");
        Seed(s => s.AllowDamage = true, NothingEstate);
        Request("settings-allow_damage");
        Seed(s => s.BlockTerraform = true, NothingEstate);
        Request("settings-block_terraform");
        Seed(s => s.AllowLandResell = false, NothingEstate);
        Request("settings-allow_land_resell_false");
        Seed(s => s.DisableCollisions = true, NothingEstate);
        Request("settings-disable_collisions");
        Seed(s => s.DisableScripts = true, NothingEstate);
        Request("settings-disable_scripts");
        Seed(s => s.DisablePhysics = true, NothingEstate);
        Request("settings-disable_physics");
        Seed(s => s.BlockFly = true, NothingEstate);
        Request("settings-block_fly");
        Seed(s => s.RestrictPushing = true, NothingEstate);
        Request("settings-restrict_pushing");
        Seed(s => s.AllowLandJoinDivide = false, NothingEstate);
        Request("settings-allow_land_join_divide_false");
        Seed(s => s.BlockShowInSearch = true, NothingEstate);
        Request("settings-block_show_in_search");
        Seed(s => s.GodBlockSearch = true, NothingEstate);
        Request("settings-god_block_search");
        Seed(s => s.Casino = true, NothingEstate);
        Request("settings-casino");
        Seed(s => s.Sandbox = true, NothingEstate);
        Request("settings-sandbox");
        Seed(s => s.AgentLimit = 77, NothingEstate);
        Request("settings-agent_limit_77");
        Seed(s => s.ObjectBonus = 2.5, NothingEstate);
        Request("settings-object_bonus_2.5");
        Seed(s => s.Maturity = 2, NothingEstate);
        Request("settings-maturity_2");
        Seed(s => s.WaterHeight = 33.5, NothingEstate);
        Request("settings-water_height_33.5");
        Seed(s => s.TerrainRaiseLimit = 55, NothingEstate);
        Request("settings-terrain_raise_limit_55");
        Seed(s => s.TerrainLowerLimit = -40, NothingEstate);
        Request("settings-terrain_lower_limit_-40");

        Seed(Nothing, e => e.EstateID = 120);
        Request("estate-estate_id_120");
        Seed(Nothing, e => e.ParentEstateID = 7);
        Request("estate-parent_estate_id_7");
        Seed(Nothing, e => e.PricePerMeter = 3);
        Request("estate-price_per_meter_3");
        Seed(Nothing, e => e.RedirectGridX = 5);
        Request("estate-redirect_grid_x_5");
        Seed(Nothing, e => e.RedirectGridY = -6);
        Request("estate-redirect_grid_y_-6");
        Seed(Nothing, e => e.BillableFactor = 1.25f);
        Request("estate-billable_factor_1.25");
        Seed(Nothing, e => e.AllowVoice = false);
        Request("estate-allow_voice_false");
        Seed(Nothing, e => e.AllowLandmark = false);
        Request("estate-allow_landmark_false");
        Seed(Nothing, e => e.AllowSetHome = false);
        Request("estate-allow_set_home_false");
        Seed(Nothing, e => e.BlockDwell = true);
        Request("estate-block_dwell");
        Seed(Nothing, e => e.ResetHomeOnTeleport = true);
        Request("estate-reset_home_on_teleport");
        Seed(Nothing, e => e.AllowEnvironmentOverride = true);
        Request("estate-allow_environment_override");
        // Vacuous by the pin's construction, kept because the row names the
        // commented-out condition at 165-166: `EstateSettings.FixedSun`'s
        // setter hard-codes `m_FixedSun = false` (EstateSettings.cs 126-131),
        // so the field cannot be made true, and that condition reads
        // `Scene.RegionInfo.RegionSettings.FixedSun` (RegionSettings.cs
        // 397-401), whose getter always answers false. The row records the
        // same no-SunFixed-bit word the `fresh` row does.
        Seed(Nothing, e => e.FixedSun = true);
        Request("estate-fixed_sun");

        // The boundaries the packet's own casts move: 6643 truncates
        // `maxAgents` to a byte and 6660-6662 cast the capacities unchecked,
        // so the args keep the whole int and the truncation is the packet's.
        Seed(s => s.AgentLimit = 300, NothingEstate);
        Request("boundary-agent_limit_300");
        Seed(s => s.AgentLimit = -5, NothingEstate);
        Request("boundary-agent_limit_negative");
        Seed(s => s.AgentLimit = 255, NothingEstate);
        Request("boundary-agent_limit_255");
        foreach (int maturity in new[] { -1, 0, 13, 14, 21, 22, 100 })
        {
            Seed(s => s.Maturity = maturity, NothingEstate);
            Request($"boundary-maturity_{maturity}");
        }
        Seed(s => s.ObjectBonus = -1.5, NothingEstate);
        Request("boundary-object_bonus_negative");
        Seed(s => s.WaterHeight = 0, NothingEstate);
        Request("boundary-water_height_zero");

        // 1915-1916 read the two capacities off `Scene.RegionInfo`, not off
        // the settings: `AgentCapacity` is the region section's `MaxAgents`
        // and `ObjectCapacity` its `MaxPrims`. The scene's own `ObjectCapacity`
        // is what the test harness loaded, so it is recorded rather than set.
        world.Scene.RegionInfo.RegionSettings = new RegionSettings();
        world.Scene.RegionInfo.EstateSettings = new EstateSettings();
        world.Scene.RegionInfo.AgentCapacity = 250;
        Request("capacity-agent_capacity_250");
        world.Scene.RegionInfo.AgentCapacity = -1;
        Request("capacity-agent_capacity_negative");
        world.Scene.RegionInfo.AgentCapacity = 100;

        // Every condition on at once: the word with all nineteen bits set,
        // which is the row a per-bit table cannot stand in for. Three of the
        // estate conditions are already true on a fresh `EstateSettings`, so
        // this row also names the fields the fresh defaults leave set.
        Seed(
            s =>
            {
                s.AllowDamage = true;
                s.BlockTerraform = true;
                s.AllowLandResell = false;
                s.DisableCollisions = true;
                s.DisableScripts = true;
                s.DisablePhysics = true;
                s.BlockFly = true;
                s.RestrictPushing = true;
                s.AllowLandJoinDivide = true;
                s.BlockShowInSearch = true;
                s.GodBlockSearch = true;
                s.Casino = true;
                s.Sandbox = true;
            },
            e =>
            {
                e.AllowVoice = true;
                e.AllowLandmark = true;
                e.AllowSetHome = true;
                e.BlockDwell = true;
                e.ResetHomeOnTeleport = true;
                e.AllowEnvironmentOverride = true;
            });
        Request("flags-all_nineteen_set");

        Seed(
            s =>
            {
                s.AllowDamage = true;
                s.BlockTerraform = true;
                s.AllowLandResell = true;
                s.DisableCollisions = true;
                s.DisableScripts = true;
                s.DisablePhysics = true;
                s.BlockFly = true;
                s.RestrictPushing = true;
                s.AllowLandJoinDivide = true;
                s.BlockShowInSearch = true;
                s.GodBlockSearch = true;
                s.Casino = true;
                s.Sandbox = true;
                s.AgentLimit = 77;
                s.ObjectBonus = 2.5;
                s.Maturity = 2;
                s.WaterHeight = 33.5;
                s.TerrainRaiseLimit = 55;
                s.TerrainLowerLimit = -40;
            },
            e =>
            {
                e.EstateID = 120;
                e.ParentEstateID = 7;
                e.PricePerMeter = 3;
                e.RedirectGridX = 5;
                e.RedirectGridY = -6;
                e.BillableFactor = 1.25f;
            });
        Request("every_field_distinct");
    }
    // ------------------------------------------------------------------
    // Q715 (P5.13c): the estate floater's `getinfo` reply.
    //
    // Every row here runs the pin's own code end to end: `LLClientView`'s
    // private static `HandleEstateOwnerMessage` (11017-11042, the `getinfo`
    // case at 11024-11029) on a real `LLClientView` whose `m_scene` is the
    // fixture scene, whose `OnDetailedEstateDataRequest` the real
    // `EstateManagementModule.ClientSendDetailedEstateData` (495-499) is
    // subscribed to the way `EventManager_OnNewClient` (2335) subscribes it,
    // and whose `OutPacket` writes through the pin's own `LLUDPClient`,
    // throttle buckets and serializers onto a loopback socket. What comes back
    // is the datagram a viewer opening the floater would receive.
    //
    // `AgentData.TransactionID` is `UUID.Random()` per packet (6517, 6700), so
    // it is the one field no two runs share. The rows carry a sentinel in its
    // place and a separate row measures that it really is random.
    // ------------------------------------------------------------------

    /// One estate the floater cases read. Every field the reply carries is set
    /// to a value no other field uses, so a swap between two parameters cannot
    /// pass, and the ban list carries a zero row beside the real ones so
    /// `SendBannedUserList`'s filter (6626-6630) has something to drop.
    sealed class FloaterEstate
    {
        public uint EstateId = 120;
        public string Name = "Ferroan Floater Estate";
        public UUID Owner = UUID.Parse("00000000-0000-0000-0000-0000000000d1");
        public string AbuseEmail = "abuse@floater.example.test";
        public uint ParentEstateId = 7;
        public UUID Covenant = UUID.Parse("00000000-0000-0000-0000-0000000000d2");
        public int CovenantChanged = 1764720000;
        public UUID[] Managers =
        {
            UUID.Parse("00000000-0000-0000-0000-0000000000d3"),
            UUID.Parse("00000000-0000-0000-0000-0000000000d4"),
        };
        public UUID[] Allowed =
        {
            UUID.Parse("00000000-0000-0000-0000-0000000000d5"),
            UUID.Parse("00000000-0000-0000-0000-0000000000d6"),
            UUID.Parse("00000000-0000-0000-0000-0000000000d7"),
        };
        public UUID[] Groups = { UUID.Parse("00000000-0000-0000-0000-0000000000d8") };
        public EstateBan[] Bans =
        {
            new() { BannedUserID = UUID.Parse("00000000-0000-0000-0000-0000000000d9") },
            // The zero row `SendBannedUserList` skips (6628-6629).
            new() { BannedUserID = UUID.Zero },
            new() { BannedUserID = UUID.Parse("00000000-0000-0000-0000-0000000000da") },
        };

        /// The same estate with every list empty and every text field at its
        /// `EstateSettings` initializer, which is what a region with no estate
        /// row reads (`RegionInfo.cs` 213-219).
        public static FloaterEstate Fresh() => new()
        {
            EstateId = 0,
            Name = "My Estate",
            Owner = UUID.Zero,
            AbuseEmail = string.Empty,
            ParentEstateId = 1,
            Covenant = UUID.Zero,
            CovenantChanged = 0,
            Managers = Array.Empty<UUID>(),
            Allowed = Array.Empty<UUID>(),
            Groups = Array.Empty<UUID>(),
            Bans = Array.Empty<EstateBan>(),
        };
    }

    /// One capture's socket, server shell, client at sequence 1 and view shell
    /// over the fixture scene: the same shape the money oracle's harness uses,
    /// so the packet classes, the serializers and the send path are the pin's
    /// own and only the ids and the scene are supplied.
    sealed class FloaterHarness : IDisposable
    {
        public UdpClient Listener { get; }
        public LLUDPClient Client { get; }
        public LLClientView View { get; }
        TokenBucket ThrottleParent { get; }

        public FloaterHarness(Scene scene, UUID agent, UUID session)
        {
            Listener = new UdpClient(new IPEndPoint(IPAddress.Loopback, 0));
            IPEndPoint remote = (IPEndPoint)Listener.Client.LocalEndPoint;
            Socket serverSocket = new(AddressFamily.InterNetwork, SocketType.Dgram, ProtocolType.Udp);
            serverSocket.Bind(new IPEndPoint(IPAddress.Loopback, 0));
            LLUDPServer server = (LLUDPServer)RuntimeHelpers.GetUninitializedObject(typeof(LLUDPServer));
            SetMember(server, "m_udpSocket", serverSocket);
            ThrottleRates rates = new(new IniConfigSource(new StringReader("")));
            ThrottleParent = new TokenBucket(null, rates.Total, rates.Total);
            Client = new LLUDPClient(server, rates, ThrottleParent, 1, UUID.Zero, remote, 0, 0);
            if (!Client.IsConnected)
                throw new InvalidOperationException("client is not connected");
            // A fresh bucket starts empty and skips its first drip for 1000
            // clock seconds (`TokenBucket.cs` 184), so `RemoveTokens` finds no
            // tokens and the Task outbox would hold the capture forever.
            PrimeBuckets();
            // LLClientView's real constructor subscribes HandleHasUpdates and
            // HandleQueueEmpty (543-544); this shell skips it, and an empty
            // queue would otherwise fire the null event.
            Client.HasUpdates += _ => false;
            Client.OnQueueEmpty += _ => { };
            View = (LLClientView)RuntimeHelpers.GetUninitializedObject(typeof(LLClientView));
            SetMember(View, "m_udpServer", server);
            SetMember(View, "m_udpClient", Client);
            SetMember(View, "m_agentId", agent);
            SetMember(View, "m_sessionId", session);
            // The gate at 11025 reads `c.m_scene.Permissions`, so the view's
            // scene is the fixture scene with the real permissions module.
            SetMember(View, "m_scene", scene);
        }

        /// The module's private handler, subscribed to the view's event the way
        /// `EventManager_OnNewClient` (2335) subscribes it. The reflection frame
        /// is the oracle's; the method body the pin's is.
        public void Subscribe(EstateManagementModule estate)
        {
            MethodInfo handler = typeof(EstateManagementModule).GetMethod(
                "ClientSendDetailedEstateData", BindingFlags.Instance | BindingFlags.NonPublic);
            if (handler == null)
                throw new InvalidOperationException("ClientSendDetailedEstateData was not found");
            View.OnDetailedEstateDataRequest += (client, invoice) =>
                handler.Invoke(estate, new object[] { client, invoice });
        }

        /// `HandleEstateOwnerMessage`'s `getinfo` case (11024-11029), fired the
        /// way the handler table fires it: a real packet, the real private
        /// static handler, and the gate reading the real permissions module.
        public void FireGetInfo(UUID invoice)
        {
            var packet = new EstateOwnerMessagePacket();
            packet.AgentData.AgentID = View.AgentId;
            packet.AgentData.SessionID = View.SessionId;
            packet.MethodData.Invoice = invoice;
            packet.MethodData.Method = Utils.StringToBytes("getinfo");
            MethodInfo handler = typeof(LLClientView).GetMethod(
                "HandleEstateOwnerMessage", BindingFlags.Static | BindingFlags.NonPublic);
            if (handler == null)
                throw new InvalidOperationException("HandleEstateOwnerMessage was not found");
            handler.Invoke(null, new object[] { View, packet });
        }

        /// Every datagram the send path produced, in order. The first receive
        /// waits for the throttle's first drip; the rest confirm the queue is
        /// dry.
        public List<byte[]> Drain()
        {
            Flush();
            var drained = new List<byte[]>();
            byte[] first = TryReceiveOne(3000);
            if (first == null)
                return drained;
            drained.Add(first);
            byte[] next = TryReceiveOne(400);
            while (next != null)
            {
                drained.Add(next);
                next = TryReceiveOne(400);
            }
            return drained;
        }

        /// Drains the client's outboxes the way `LLUDPServer`'s send loop does.
        ///
        /// `DequeueOutgoing` sends at most one packet per category per call and
        /// answers false on a pass that sent nothing (`LLUDPClient.cs` 546-620),
        /// so the buckets are primed before every pass. One drip refills a
        /// bucket to its burst (`TokenBucket.cs` 287-309) and an unprimed pass
        /// stops at the first packet the throttle cannot pay for, which on a
        /// five-packet reply records one datagram and nothing of the four
        /// lists.
        public void Flush()
        {
            for (int pass = 0; pass < 256; pass++)
            {
                PrimeBuckets();
                if (!Client.DequeueOutgoing())
                    break;
            }
        }

        void PrimeBuckets()
        {
            Prime(ThrottleParent);
            Prime((TokenBucket)GetMember(Client, "m_throttleClient"));
            foreach (TokenBucket bucket in (Array)GetMember(Client, "m_throttleCategories"))
                Prime(bucket);
        }

        byte[] TryReceiveOne(int milliseconds)
        {
            Listener.Client.ReceiveTimeout = milliseconds;
            IPEndPoint from = new(IPAddress.Any, 0);
            try
            {
                return Listener.Receive(ref from);
            }
            catch (SocketException)
            {
                return null;
            }
        }

        static void Prime(TokenBucket bucket) => SetMember(bucket, "m_lastDrip", Util.GetTimeStamp() - 1.0);

        public void Dispose() => Listener.Dispose();
    }

    /// The estate floater's rows: the gate, the packet order, the parameters,
    /// the chunking, the ban filter, the fresh-estate defaults and the
    /// `Utils.StringToBytes` encoding the two text parameters ride.
    static void FloaterCases(List<string> cases, World world)
    {
        var invoice = UUID.Parse("00000000-0000-0000-0000-0000000000e1");
        var viewer = UUID.Parse("00000000-0000-0000-0000-0000000000e2");
        var session = UUID.Parse("00000000-0000-0000-0000-0000000000e3");

        // The gate first, on the estate the cases below install: the owner and
        // a manager are admitted, a stranger and the nil UUID are not
        // (`Scene.Permissions.cs` 867-880 through `PermissionsModule.cs`
        // 1548-1560), and 11025 asks with `ownerCommand` false.
        FloaterEstate estate = new();
        Apply(world, estate);
        cases.Add($"floater gate owner -> {world.Scene.Permissions.CanIssueEstateCommand(estate.Owner, false)}");
        cases.Add($"floater gate manager -> {world.Scene.Permissions.CanIssueEstateCommand(estate.Managers[0], false)}");
        cases.Add($"floater gate stranger -> {world.Scene.Permissions.CanIssueEstateCommand(StrangerId, false)}");
        cases.Add($"floater gate nil -> {world.Scene.Permissions.CanIssueEstateCommand(UUID.Zero, false)}");

        // A stranger's `getinfo` sends nothing at all: the case returns at
        // 11029 without raising the event, so there is no packet, no alert and
        // no error. The same for the nil UUID, which every branch rejects.
        Capture(cases, world, estate, session, invoice, "stranger", StrangerId);
        Capture(cases, world, estate, session, invoice, "nil", UUID.Zero);

        // The owner and a manager both get the whole reply.
        Capture(cases, world, estate, session, invoice, "owner", estate.Owner);
        Capture(cases, world, estate, session, invoice, "manager", estate.Managers[0]);

        // A region with no estate row: the fresh `EstateSettings`
        // initializers, and the four empty lists still each send their one
        // packet, because `SendEstateList` is a do/while (6507-6564).
        //
        // The initializer for `EstateOwner` is `UUID.Zero` (EstateSettings.cs
        // 228), and the gate at 11025 refuses the nil UUID — the `floater nil
        // datagrams` row above measures that refusal — so an initializer estate
        // sends nothing to anyone. The capture puts the viewer in that one
        // field to reach the send path, and the row beside it records the
        // initializer the field holds.
        FloaterEstate fresh = FloaterEstate.Fresh();
        cases.Add($"floater fresh owner-initializer -> {FloaterEstate.Fresh().Owner}");
        fresh.Owner = viewer;
        Apply(world, fresh);
        Capture(cases, world, fresh, session, invoice, "fresh", viewer);

        // 64 managers: `SendEstateList` sends 63 and then the remainder
        // (6509-6512), so the managers list is two packets and the reply is
        // six in all.
        FloaterEstate many = new();
        var managers = new List<UUID>();
        for (uint index = 0; index < 64; index++)
            managers.Add(UUID.Parse($"00000000-0000-0000-0000-00000000{index:x4}"));
        many.Managers = managers.ToArray();
        Apply(world, many);
        Capture(cases, world, many, session, invoice, "many", many.Owner);

        // TB298 on the wire: an estate name wider than the one byte the (260)
        // template gives a parameter. `stringtobytes wide` below measures the
        // 301 bytes `Utils.StringToBytes` hands the serializer without a limit;
        // this row measures what the pin's own packet writer does with them and
        // what the datagram looks like after.
        FloaterEstate wide = new();
        wide.Name = new string('x', 300);
        Apply(world, wide);
        Capture(cases, world, wide, session, invoice, "wide", wide.Owner);

        // The transaction id is `UUID.Random()` per packet (6517, 6700): the
        // packets inside one fire carry different ids, none of them the
        // invoice, and two fires over one estate differ in them and in nothing
        // else. These are the rows that let the rows above replace the field.
        Apply(world, estate);
        using (var harness = new FloaterHarness(world.Scene, estate.Owner, session))
        {
            harness.Subscribe(world.Estate);
            harness.FireGetInfo(invoice);
            List<byte[]> first = harness.Drain();
            harness.FireGetInfo(invoice);
            List<byte[]> second = harness.Drain();
            var ids = new HashSet<UUID>();
            foreach (byte[] datagram in first)
            {
                if (Decode(datagram) is EstateOwnerMessagePacket packet)
                    ids.Add(packet.AgentData.TransactionID);
            }
            cases.Add($"floater transaction fires -> {first.Count} {second.Count}");
            cases.Add($"floater transaction distinct in one fire -> {ids.Count} of {first.Count}");
            cases.Add($"floater transaction is the invoice -> {ids.Contains(invoice)}");
            cases.Add($"floater transaction fields same -> {SameFields(first, second)}");
        }
    }

    /// The sixteen `EstateSettings` bools `GetEstateFlags` reads, by their
    /// private field names in the order the method tests them.
    static readonly string[] EstateFlagFields =
    {
        "m_AllowLandmark",           // 59, true
        "m_AllowSetHome",            // 73, true
        "m_ResetHomeOnTeleport",     // 199, false
        "m_TaxFree",                 // 206, false; the bit comes from !TaxFree
        "m_PublicAccess",            // 213, true; two bits
        "m_BlockDwell",              // 185, false
        "m_AllowDirectTeleport",     // 148, true
        "m_EstateSkipScripts",       // 192, false
        "m_DenyAnonymous",           // 155, false
        "m_DenyIdentified",          // 163, false
        "m_DenyTransacted",          // 171, false
        "m_AllowParcelChanges",      // 66, true
        "m_AbuseEmailToEstateOwner", // 178, false
        "m_AllowVoice",              // 141, true
        "m_DenyMinors",              // 235, false
        "m_AllowEnviromentOverride", // 242, false; the column's spelling
    };

    /// The word `estateupdateinfo`'s parameter 3 carries, on the real
    /// `EstateManagementModule.GetEstateFlags` over the real scene: the fresh
    /// `EstateSettings` word, the sixteen defaults it is computed from, every
    /// one of them flipped to the other value with the bits the flip moves,
    /// and the two `DoDeny` factor rows that measure the stock region's
    /// suppressed word. The bit values are the `OpenMetaverse.RegionFlags`
    /// enum of the pinned 1.2.9 package, which is not readable from this host,
    /// so the rows measure them rather than quote them.
    static void EstateFlagsCases(List<string> cases, World world)
    {
        EstateSettings settings = new();
        world.Scene.RegionInfo.EstateSettings = settings;
        uint fresh = world.Estate.GetEstateFlags();
        cases.Add($"estateflags fresh -> {fresh}");
        var defaults = new List<string>();
        foreach (string name in EstateFlagFields)
            defaults.Add($"{name}={GetMember(settings, name)}");
        cases.Add($"estateflags defaults -> {string.Join(" ", defaults)}");
        foreach (string name in EstateFlagFields)
        {
            bool before = (bool)GetMember(settings, name);
            SetMember(settings, name, !before);
            uint flipped = world.Estate.GetEstateFlags();
            SetMember(settings, name, before);
            cases.Add(
                $"estateflags {name} -> fresh={fresh} flipped={flipped} delta={flipped ^ fresh}");
        }
        // The two `DoDeny` factors (EstateSettings.cs 307-308): the
        // `DenyAnonymous` and `DenyMinors` getters (156-159, 236-239) fold
        // them into the stored bits, and `EstateManagementModule.RegionLoaded`
        // (122-123) replaces the initialisers with the negations of the two
        // `[EstateManagement]` ignore keys. The shipped ini carries the
        // section with both keys commented out (636-645), so a stock region
        // runs with both factors false and stores the bits without answering
        // them. The harness never calls `RegionLoaded`, so the rows above
        // measure the initialisers; these two measure the stock state, each
        // factor off with its stored bit on.
        foreach ((string factor, string name) in new (string, string)[]
        {
            ("DoDenyAnonymous", "m_DenyAnonymous"),
            ("DoDenyMinors", "m_DenyMinors"),
        })
        {
            SetMember(settings, factor, false);
            SetMember(settings, name, true);
            uint suppressed = world.Estate.GetEstateFlags();
            SetMember(settings, name, false);
            SetMember(settings, factor, true);
            cases.Add(
                $"estateflags {factor}=false {name}=true -> fresh={fresh} flipped={suppressed} delta={suppressed ^ fresh}");
        }
    }

    /// Install one estate on the fixture scene: the estate settings the reply
    /// reads and the region settings' two covenant fields.
    static void Apply(World world, FloaterEstate estate)
    {
        var settings = new EstateSettings
        {
            EstateID = estate.EstateId,
            EstateName = estate.Name,
            EstateOwner = estate.Owner,
            AbuseEmail = estate.AbuseEmail,
            ParentEstateID = estate.ParentEstateId,
            EstateManagers = estate.Managers,
            EstateAccess = estate.Allowed,
            EstateGroups = estate.Groups,
            EstateBans = estate.Bans,
        };
        world.Scene.RegionInfo.EstateSettings = settings;
        world.Scene.RegionInfo.RegionSettings.Covenant = estate.Covenant;
        world.Scene.RegionInfo.RegionSettings.CovenantChangedDateTime = estate.CovenantChanged;
    }

    /// One `getinfo` fire over one estate, recorded packet by packet.
    static void Capture(
        List<string> cases,
        World world,
        FloaterEstate estate,
        UUID session,
        UUID invoice,
        string label,
        UUID agent)
    {
        using var harness = new FloaterHarness(world.Scene, agent, session);
        harness.Subscribe(world.Estate);
        // A handler that throws records its own exception rather than ending the
        // run: the wide-name case below is the one that may, and what the pin
        // does when a parameter will not fit the field is the measurement.
        string fire = "ok";
        try
        {
            harness.FireGetInfo(invoice);
        }
        catch (Exception error)
        {
            Exception cause = error is TargetInvocationException raised
                ? raised.InnerException ?? error
                : error;
            fire = $"EX:{cause.GetType().Name}";
        }
        cases.Add($"floater {label} fire -> {fire}");
        List<byte[]> datagrams = harness.Drain();
        cases.Add($"floater {label} datagrams -> {datagrams.Count}");
        for (int index = 0; index < datagrams.Count; index++)
            RecordPacket(cases, label, index, datagrams[index]);
    }

    /// One captured datagram: the header the pin's own decoder read, the decoded
    /// fields, the pin's own re-encoding of them, and the wire form that
    /// re-encoding codes into. Neither row that would carry the random
    /// transaction id carries it; both hold a sentinel in its place, so the file
    /// is the same on every run.
    static void RecordPacket(List<string> cases, string label, int index, byte[] datagram)
    {
        Packet decoded;
        try
        {
            decoded = Decode(datagram);
        }
        catch (Exception error)
        {
            // Neither the bytes nor the length is recorded. A datagram that does
            // not decode still carries the drawn transaction id, and `ZeroEncode`
            // escapes every run of zeros in it, so the hex differs from run to
            // run and the length differs with the id's zero structure. What the
            // row can say reproducibly is that the decode failed and with what,
            // which is the half a reader needs to tell a broken recorder from an
            // estate the pin cannot answer.
            cases.Add(
                $"floater {label} packet {index} undecoded -> EX:{error.GetType().Name}");
            return;
        }
        // `UUID.Random()` (6517 and 6700) draws a fresh transaction id for every
        // packet, and the drawn id is in three of the rows below: in the
        // re-encoding as its plain sixteen bytes, in the wire form as its
        // zero-coded ones, and in the wire form's length, because an id carrying
        // zeros codes shorter than one that does not. So every row records the
        // packet with that one field set to sixteen `0xEE` bytes, re-encoded —
        // and the wire form re-coded through the pin's own `ZeroEncode`, which
        // the sentinel codes to itself. A sentinel with no zero byte makes the
        // row the same on every run however the draw fell; masking the region
        // two codings differ in would not, because an id whose first byte is
        // zero merges into the run of nil ids before it and the byte that moves
        // is that run's own count.
        //
        // `coded` is the length of the wire form the rows carry. The datagram
        // that arrived contributes none of them, and the one row that could
        // report it — its own length — is left out for the same reason.
        UUID transaction =
            (decoded as EstateOwnerMessagePacket)?.AgentData.TransactionID ?? UUID.Zero;
        if (!TryWithoutTransaction(decoded, transaction, out byte[] plain))
        {
            // Every packet of these captures carries its id in `AgentData`, so
            // this is a bug in the recorder and not an observation. Say so and
            // record nothing rather than record a packet with the drawn id
            // still in it.
            cases.Add($"floater {label} packet {index} unplaced -> the decode has no transaction id");
            return;
        }
        byte[] coded = Coded(plain);
        cases.Add(
            $"floater {label} packet {index} type={decoded.GetType().Name} " +
            $"id={(int)decoded.Header.ID} reliable={decoded.Header.Reliable} " +
            $"zerocoded={decoded.Header.Zerocoded} sequence={decoded.Header.Sequence} " +
            $"length={decoded.Length} coded={coded.Length}");
        cases.Add($"floater {label} packet {index} reencoded={Hex(plain)}");
        // The wire form is the datagram the pin wrote for every packet but the
        // `wide` one: its name's length byte wrapped (TB298), so the pin's own
        // receive-side decoder misaligns and the decode is not the packet that
        // was sent. That row says `reconstructed ` rather than passing a
        // re-encoding off for the wire.
        string matched = Coded(decoded.ToBytes()).AsSpan().SequenceEqual(datagram)
            ? ""
            : "reconstructed ";
        if (decoded is not EstateOwnerMessagePacket message)
        {
            cases.Add($"floater {label} packet {index} hex={matched}{Hex(coded)}");
            return;
        }
        cases.Add(
            $"floater {label} packet {index} method={Text(message.MethodData.Method)} " +
            $"invoice={message.MethodData.Invoice} agent={message.AgentData.AgentID} " +
            $"session={message.AgentData.SessionID} params={message.ParamList.Length}");
        for (int slot = 0; slot < message.ParamList.Length; slot++)
            cases.Add($"floater {label} packet {index} param {slot} {Describe(message.ParamList[slot].Parameter)}");
        cases.Add($"floater {label} packet {index} hex={matched}{Hex(coded)}");
    }

    /// The datagram through the pin's own receive-side decoder, the call
    /// `LLUDPServer` makes for every packet it reads.
    static Packet Decode(byte[] datagram)
    {
        if (datagram.Length < 10)
            throw new InvalidOperationException("datagram shorter than the header");
        int length = datagram.Length;
        // The pin decodes into a pooled `UDPPacketBuffer` (`LLUDPServer.cs`
        // 1213-1223), so the row is measured against a buffer of that size and
        // no other. A zero-run escape stands for up to 255 bytes and a UUID is
        // mostly zeros, so the decoded form is several times the coded one for a
        // list of ids: at twice the coded length plus slack the 63-id managers
        // packet threw `IndexOutOfRangeException` out of `Helpers.ZeroDecode`,
        // and at the runs' own size the wide-name packet — whose length byte
        // wrapped — threw `MalformedDataException` where this size answers it
        // with a misaligned parse. Bytes past the decoded stream are whatever
        // the buffer held, so a parameter read out there is not a measurement.
        byte[] zeroBuffer = new byte[UDPPacketBuffer.BUFFER_SIZE];
        Packet packet = Packet.BuildPacket(datagram, ref length, zeroBuffer);
        if (packet == null)
            throw new InvalidOperationException("the datagram did not decode to a known packet");
        return packet;
    }

    /// The decoded packet re-encoded with the random transaction id replaced by
    /// sixteen `0xEE` bytes. The id is looked for by its own bytes, which the
    /// un-coded packet carries verbatim at `AgentData`'s third LLUUID
    /// (`message_template.msg` 5766-5770); the offset is not computed from the
    /// template because `ToBytes` writes the four message-number bytes the six
    /// raw header bytes of `ZeroEncode` (711-713) do not cover. `false` when the
    /// id is not in the packet at all, which the rows report rather than mask at
    /// a guessed position.
    static bool TryWithoutTransaction(Packet decoded, UUID transaction, out byte[] plain)
    {
        plain = decoded.ToBytes();
        byte[] id = transaction.GetBytes();
        for (int start = 0; start + id.Length <= plain.Length; start++)
        {
            if (plain.AsSpan(start, id.Length).SequenceEqual(id))
            {
                Array.Fill(plain, (byte)0xEE, start, id.Length);
                return true;
            }
        }
        return false;
    }

    /// The packet through the pin's own `ZeroEncode` (711-750). It escapes
    /// *every* run of zeros as `00 <count>`, so one zero byte becomes two and
    /// the coded form of a field is not the field's own bytes.
    static byte[] Coded(byte[] plain)
    {
        byte[] dest = new byte[plain.Length * 3 + 64];
        int length = LLUDPServer.ZeroEncode(plain, plain.Length, dest);
        return dest.AsSpan(0, length).ToArray();
    }

    /// One parameter: the text when every byte is printable ASCII, and the raw
    /// bytes otherwise, which is how the sixteen-byte id blocks read.
    static string Describe(byte[] parameter)
    {
        if (parameter.Length == 16 && !IsText(parameter))
            return $"uuid={Hex(parameter)}";
        return IsText(parameter) ? $"text={Escape(Text(parameter))}" : $"hex={Hex(parameter)}";
    }

    static bool IsText(byte[] bytes)
    {
        foreach (byte value in bytes)
        {
            if (value < 0x20 || value > 0x7E)
                return false;
        }
        return true;
    }

    /// The decoded text of a recorded field, with its control characters and
    /// quotes spelled out, so a parameter carrying an embedded NUL or a
    /// multi-byte character is one line.
    static string Text(byte[] bytes) => Escape(Encoding.UTF8.GetString(bytes));

    static string Escape(string text)
    {
        var builder = new StringBuilder();
        foreach (char character in text)
        {
            switch (character)
            {
                case '\n':
                    builder.Append("\\n");
                    break;
                case '\r':
                    builder.Append("\\r");
                    break;
                case '\t':
                    builder.Append("\\t");
                    break;
                case '"':
                    builder.Append("\\\"");
                    break;
                case '\\':
                    builder.Append("\\\\");
                    break;
                default:
                    if (character < 0x20 || character == 0x7F)
                        builder.Append($"\\u{(int)character:x4}");
                    else
                        builder.Append(character);
                    break;
            }
        }
        return builder.ToString();
    }


    /// Two fires compared with the random transaction id left out: the method,
    /// the invoice, the agent and the session and every parameter of every
    /// packet, in order. The raw datagrams cannot answer this, because the
    /// sequence number moves between fires (`LLUDPServer.cs` 1119-1124) and the
    /// transaction id is random in both.
    static bool SameFields(List<byte[]> first, List<byte[]> second)
    {
        if (first.Count != second.Count)
            return false;
        for (int index = 0; index < first.Count; index++)
        {
            if (Decode(first[index]) is not EstateOwnerMessagePacket left)
                return false;
            if (Decode(second[index]) is not EstateOwnerMessagePacket right)
                return false;
            if (left.MethodData.Invoice != right.MethodData.Invoice)
                return false;
            if (left.AgentData.AgentID != right.AgentData.AgentID)
                return false;
            if (left.AgentData.SessionID != right.AgentData.SessionID)
                return false;
            if (Hex(left.MethodData.Method) != Hex(right.MethodData.Method))
                return false;
            if (left.ParamList.Length != right.ParamList.Length)
                return false;
            for (int slot = 0; slot < left.ParamList.Length; slot++)
            {
                if (Hex(left.ParamList[slot].Parameter) != Hex(right.ParamList[slot].Parameter))
                    return false;
            }
        }
        return true;
    }

    /// The encoding the two text parameters ride, measured on the pin's own
    /// `Utils.StringToBytes` from the `UtopiaSkye.OpenMetaverse` assembly the
    /// pin links: the empty field, the trailing NUL, the embedded NUL it does
    /// not stop at, the multi-byte field and the field wider than the one byte
    /// the (260) template gives the parameter.
    static void StringToBytesCases(List<string> cases)
    {
        void Row(string label, string text)
        {
            byte[] bytes = Utils.StringToBytes(text);
            cases.Add($"stringtobytes {label} -> len={bytes.Length} {Describe(bytes)}");
        }

        Row("empty", string.Empty);
        Row("ascii", "Estate Name");
        Row("trailing-nul", "ab\0");
        Row("embedded-nul", "ab\0cd");
        Row("utf8", "éü");
        Row("wide", new string('x', 300));
        Row("two-fifty-four", new string('x', 254));
        Row("two-fifty-five", new string('x', 255));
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

    static object GetMember(object target, string name)
    {
        for (Type cursor = target.GetType(); cursor != null; cursor = cursor.BaseType)
        {
            FieldInfo field = cursor.GetField(
                name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (field != null)
                return field.GetValue(target);
        }
        throw new InvalidOperationException(name + " was not found");
    }

    /// Q622 (P5.18b): the viewer water write, the pin's own
    /// `EstateManagementModule.SetRegionTerrainSettings` (720-755) and
    /// `ChangeWaterHeight` (2313-2325), on a fresh seeded `RegionSettings` per
    /// case.
    ///
    /// Three things make the gate at 747 observable rather than argued. The
    /// scene is given a recording [`PhysicsScene`], so 747's
    /// `Scene.PhysicsScene != null` half is the pin's and `SetWaterLevel` is
    /// recorded with the value the pin passes; `PhysicsEnabled` is set per row,
    /// its other half; and the seed's water height differs from the value
    /// written, so `lastwaterlevel != WaterHeight` (734, 747) is the pin's own
    /// comparison. The two tail events the method ends with are subscribed per
    /// row, so the order 753-755 leaves is recorded and a refusal at 728-729
    /// shows an empty tail beside an unchanged snapshot.
    ///
    /// The scene has no clients, so `SendRegionInfoPacketToAll` (753, which is
    /// `Scene.ForEachClient(HandleRegionInfoRequest)`, 2202-2209) is the no-op
    /// it is on a region no viewer has joined — the same limitation Q621's
    /// handshake rows carry, and what Ferroan's two-viewer feed test pins
    /// instead. `FixedSun` and `SunPosition` (397-407) are inert properties
    /// whose setters discard the value, so 744-745 cannot move them whatever
    /// the packet says; the snapshot carries `use_estate_sun`, the one sun
    /// field 743 would have written.
    static void WaterCases(List<string> cases, World world)
    {
        bool wasPhysics = world.Scene.PhysicsEnabled;
        PhysicsScene wasScene = world.Scene.PhysicsScene;
        RegionSettings wasSettings = world.Scene.RegionInfo.RegionSettings;

        void Row(
            string group,
            string name,
            (double Water, double Raise, double Lower) seed,
            Action<RegionSettings> call,
            bool physics,
            bool recording)
        {
            var settings = WaterSeed(seed);
            var recorder = new WaterRecorder();
            var tail = new List<string>();
            RegionSettings.SaveDelegate save = _ => tail.Add("save");
            ChangeDelegate change = _ => tail.Add("trigger");
            world.Scene.RegionInfo.RegionSettings = settings;
            world.Scene.PhysicsEnabled = physics;
            world.Scene.PhysicsScene = recording ? recorder : null;
            settings.OnSave += save;
            world.Estate.OnRegionInfoChange += change;
            try
            {
                string observation = Safe(() =>
                {
                    call(settings);
                    return Observation(settings, recorder, tail);
                });
                cases.Add(
                    $"water260 {group} {name} physics={(physics ? "on" : "off")} "
                    + $"scene={(recording ? "recording" : "null")} -> {observation}");
            }
            finally
            {
                settings.OnSave -= save;
                world.Estate.OnRegionInfoChange -= change;
                world.Scene.RegionInfo.RegionSettings = wasSettings;
                world.Scene.PhysicsEnabled = wasPhysics;
                world.Scene.PhysicsScene = wasScene;
            }
        }

        // 11106-11114: the nine arguments the (260) case converts. 743-745
        // leave the sun assignments commented out; the snapshot's
        // `use_estate_sun` records the seed's own default surviving, and
        // that is the whole of what a row can show: the oracle's
        // UseEstateSun argument is that same `true`, and FixedSun and
        // SunPosition are inert setters.
        void Viewer(string name, float water, float raise, float lower) => Row(
            "set", name, (21.5, 111.5, -111.5),
            settings => world.Estate.SetRegionTerrainSettings(
                water, raise, lower, true, false, 7.5f, false, true, 19.25f),
            true, true);

        // 730-732: the method's three clamps, inside the properties' own. The
        // seed's raise and lower are outside the method's ranges, so a refused
        // row shows them untouched and a written row shows the clamp.
        Viewer("in_range", 20.0f, 50.0f, -50.0f);
        Viewer("water_at_max", 100.0f, 50.0f, -50.0f);
        Viewer("water_above_max", 250.0f, 50.0f, -50.0f);
        Viewer("water_past_property_max", 9000.0f, 50.0f, -50.0f);
        Viewer("water_below_zero", -50.0f, 50.0f, -50.0f);
        Viewer("water_just_past_max", 100.00001f, 50.0f, -50.0f);
        Viewer("raise_at_max", 20.0f, 100.0f, -50.0f);
        Viewer("raise_above_max", 250.0f, 250.0f, -50.0f);
        Viewer("raise_below_zero", 20.0f, -50.0f, -50.0f);
        Viewer("raise_just_past_max", 20.0f, 100.00001f, -50.0f);
        Viewer("lower_at_min", 20.0f, 50.0f, -100.0f);
        Viewer("lower_below_min", 20.0f, 50.0f, -250.0f);
        Viewer("lower_above_zero", 20.0f, 50.0f, 50.0f);
        Viewer("lower_just_past_min", 20.0f, 50.0f, -100.00001f);
        Viewer("bounds", 100.0f, 100.0f, -100.0f);
        // 731-732 clamp each argument on its own; nothing compares the two, so
        // a packet can ask for a raise below the lower limit. No row can show
        // the pair crossing, because 731 holds the raise at 0 or above and 732
        // holds the lower limit at 0 or below: the 5 below arrives clamped to
        // 0 by 732 and not compared with the 10.
        Viewer("raise_below_lower", 20.0f, 10.0f, 5.0f);
        // 728-729: a value that is not a number returns before the first
        // assignment, so the whole snapshot and the tail stay as they are.
        Viewer("nan_water", float.NaN, 50.0f, -50.0f);
        Viewer("nan_raise", 20.0f, float.NaN, -50.0f);
        Viewer("nan_lower", 20.0f, 50.0f, float.NaN);
        Viewer("infinite_water", float.PositiveInfinity, 50.0f, -50.0f);
        Viewer("negative_infinite_lower", 20.0f, 50.0f, float.NegativeInfinity);
        // A signed zero is finite, so 728 admits it and the two clamps rank
        // it differently. Math.Clamp (730-732) compares with the operators,
        // which call -0.0 equal to 0.0, so the sign survives into SetWaterLevel
        // — `setwater=[-0]` below is that. The property's clamp is
        // `Utils.Clamp` (`OpenMetaverse.Types/Utils.cs` 100-103 at
        // libopenmetaverse a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b), whose
        // body is `(value < max) ? (value > min ? value : min) : max`, so
        // -0.0 is strictly inside neither bound when one of them is +0.0 and
        // falls out on it: the minimum for the water and raise limits, the
        // maximum for the lower one. All three store +0.0.
        Viewer("negative_zero_water", -0.0f, 50.0f, -50.0f);
        Viewer("negative_zero_raise", 20.0f, -0.0f, -50.0f);
        Viewer("negative_zero_lower", 20.0f, 50.0f, -0.0f);

        // 747-748: the gate, one row per half of it. The seed's water is 21.5
        // so every written value here changes it.
        void Gate(string name, float water, bool physics, bool recording) => Row(
            "physics", name, (21.5, 111.5, -111.5),
            settings => world.Estate.SetRegionTerrainSettings(
                water, 50.0f, -50.0f, true, false, 7.5f, false, true, 19.25f),
            physics, recording);

        Gate("on_changed", 30.0f, true, true);
        Gate("on_unchanged", 21.5f, true, true);
        Gate("on_changed_to_zero", 0.0f, true, true);
        Gate("on_to_negative_zero", -0.0f, true, true);
        Gate("off_changed", 30.0f, false, true);
        Gate("null_scene_changed", 30.0f, true, false);
        // 734 reads the stored property and 747 compares the method's own
        // float, so a seed of +0.0 and a written -0.0 are equal and the call
        // is not made; the property still stores +0.0.
        Row("physics", "on_zero_to_negative_zero", (0.0, 111.5, -111.5),
            settings => world.Estate.SetRegionTerrainSettings(
                -0.0f, 50.0f, -50.0f, true, false, 7.5f, false, true, 19.25f),
            true, true);

        // 2313-2325: `ChangeWaterHeight` forwards the height it was given and
        // the region's two stored limits, so a stored limit outside the
        // method's range is clamped by a call that meant to move only the
        // water. The sun arguments it reads are the settings' own and the
        // estate's; 743-745 leave the settings' three commented out, and
        // the method never assigns the estate's.
        void Change(string name, float height, (double Water, double Raise, double Lower) seed) =>
            Row("change", name, seed, settings => world.Estate.ChangeWaterHeight(height), true, true);

        Change("stored_limits_out_of_range", 30.0f, (21.5, 111.5, -111.5));
        Change("stored_limits_in_range", 30.0f, (21.5, 50.0, -50.0));
        Change("stored_water_unchanged", 21.5f, (21.5, 50.0, -50.0));
        Change("negative_height", -30.0f, (21.5, 50.0, -50.0));
        Change("huge_height", 9000.0f, (21.5, 50.0, -50.0));
        Change("nan_height", float.NaN, (21.5, 50.0, -50.0));
        // The same call with 747's first half off: the settings still move and
        // the tail still runs, and no SetWaterLevel is recorded.
        Row("change", "physics_off", (21.5, 50.0, -50.0),
            settings => world.Estate.ChangeWaterHeight(30.0f), false, true);
    }

    /// A seeded `RegionSettings` for the water write: the three fields the
    /// method moves each carry a value distinct from the one the rows write,
    /// so a snapshot names the field a write moved and a refusal shows all
    /// three as they were. The raise and lower defaults sit outside the
    /// method's 0-to-100 and -100-to-0 ranges and inside the properties', so
    /// the two clamps are told apart.
    static RegionSettings WaterSeed((double Water, double Raise, double Lower) seed)
    {
        var settings = new RegionSettings();
        settings.WaterHeight = seed.Water;
        settings.TerrainRaiseLimit = seed.Raise;
        settings.TerrainLowerLimit = seed.Lower;
        return settings;
    }

    /// The three fields the water write moves plus the one sun field 743 would
    /// have written, each double with its bits so a signed zero shows, then
    /// the `SetWaterLevel` values the recorder holds and the tail events in
    /// the order they ran.
    static string Observation(RegionSettings settings, WaterRecorder recorder, List<string> tail)
    {
        string Field(double value) =>
            $"{value.ToString("R", CultureInfo.InvariantCulture)}/"
            + $"{BitConverter.DoubleToInt64Bits(value):x16}";
        return $"water={Field(settings.WaterHeight)} raise={Field(settings.TerrainRaiseLimit)} "
            + $"lower={Field(settings.TerrainLowerLimit)} use_estate_sun={settings.UseEstateSun} "
            + $"setwater=[{string.Join(" ", recorder.Levels.Select(level => level.ToString("R", CultureInfo.InvariantCulture)))}] "
            + $"tail={string.Join(",", tail)}";
    }

    /// A `PhysicsScene` that records `SetWaterLevel` (269), so the estate
    /// module's `Scene.PhysicsScene != null` test (747) reads a real scene and
    /// the call itself is observable. Every other member is the null body
    /// `NullPhysicsScene` gives; of the ten abstract members the estate module
    /// reaches only this one on the water path.
    sealed class WaterRecorder : PhysicsScene
    {
        public List<float> Levels { get; } = new();

        public override void SetWaterLevel(float baseheight) => Levels.Add(baseheight);

        public override PhysicsActor AddAvatar(
            string avName, Vector3 position, Vector3 velocity, Vector3 size, bool isFlying)
            => PhysicsActor.Null;

        public override void RemoveAvatar(PhysicsActor actor)
        {
        }

        public override void RemovePrim(PhysicsActor prim)
        {
        }

        public override PhysicsActor AddPrimShape(
            string primName, PrimitiveBaseShape pbs, Vector3 position, Vector3 size,
            Quaternion rotation, bool isPhysical, uint localid)
            => PhysicsActor.Null;

        public override float Simulate(float timeStep) => 0f;

        public override void SetTerrain(float[] heightMap)
        {
        }

        public override void DeleteTerrain()
        {
        }

        public override void Dispose()
        {
        }

        public override Dictionary<uint, float> GetTopColliders() => new();
    }

    // ---------------------------------------------------------------------------------
    // Q727 (P5.18c): the estate console.
    // ---------------------------------------------------------------------------------

    /// Q727 (P5.18c): the five commands `EstateManagementCommands.Initialise`
    /// (51-84) registers, run as the pin's own handlers through reflection on
    /// the real module and the real scene, the way Q724 runs
    /// `HandleChangeEstateCovenantRequest`.
    ///
    /// Every row records what the handler left and what its tail did. The tail
    /// is the row's close — "the four setters that run to the end: save,
    /// region-info change, handshake" (122-124, 160-162, 183-185, 238-240) — so
    /// three things are counted per row: the settings' `OnSave`, the module's
    /// `OnRegionInfoChange`, and the clients `sendRegionHandshakeToAll` (205-208)
    /// reached. The last needs a client in the scene's client manager, because
    /// `Scene.ForEachClient` over an empty manager is the no-op the other
    /// terrain rows record and a setter that never reached 124 would look the
    /// same as one that did.
    ///
    /// The argument conversions are recorded on their own rows too, because the
    /// console's four differ from the (260) path's: `int.Parse` where the packet
    /// runs `Convert.ToInt16`, `float.Parse` under `Culture.NumberFormatInfo`
    /// where it runs `Convert.ToSingle`, and `double.Parse` for the water height.
    /// The two differences that decide a row are the group comma, which
    /// `double.Parse` takes and `float.Parse` under a provider does not, and the
    /// `i32` range, which `int.Parse` answers where `Convert.ToInt16` throws.
    static void ConsoleCases(List<string> cases, World world)
    {
        var commands = new EstateManagementCommands(world.Estate);
        MethodInfo texture = ConsoleHandler("consoleSetTerrainTexture");
        MethodInfo pbr = ConsoleHandler("consoleSetTerrainPBR");
        MethodInfo heights = ConsoleHandler("consoleSetTerrainHeights");
        MethodInfo water = ConsoleHandler("consoleSetWaterHeight");
        MethodInfo show = ConsoleHandler("ShowEstatesCommand");

        // The scene's own coordinates, recorded rather than assumed: the filter
        // at 96-99 compares them, and a row that guessed them would be green on
        // a scene that moved.
        cases.Add($"console location -> x={world.Scene.RegionInfo.RegionLocX} " +
            $"y={world.Scene.RegionInfo.RegionLocY}");
        uint locX = world.Scene.RegionInfo.RegionLocX;
        uint locY = world.Scene.RegionInfo.RegionLocY;
        string MatchX = locX.ToString(CultureInfo.InvariantCulture);
        string MatchY = locY.ToString(CultureInfo.InvariantCulture);
        string OtherX = (locX + 1).ToString(CultureInfo.InvariantCulture);
        string OtherY = (locY + 1).ToString(CultureInfo.InvariantCulture);

        UUID Texture(int n) => UUID.Parse($"00000000-0000-0000-0000-0000000000{n:D2}");
        string Id(int n) => Texture(n).ToString();

        // Each local function takes the arguments the command line carried and
        // nothing else, so a row that omits the `<uuid>` or the `<min>` is the
        // short command TB219 records and not a compile error here.
        void SetTexture(string name, params string[] arguments)
        {
            Run(cases, "texture", name, world, commands, texture,
                WithWords(["set", "terrain", "texture"], arguments), ConsoleSnapshot);
        }

        void SetPbr(string name, params string[] arguments)
        {
            Run(cases, "pbr", name, world, commands, pbr,
                WithWords(["set", "terrain", "pbr"], arguments), ConsoleSnapshot);
        }

        void SetHeights(string name, params string[] arguments)
        {
            Run(cases, "heights", name, world, commands, heights,
                WithWords(["set", "terrain", "heights"], arguments), ConsoleSnapshot);
        }

        void SetWater(string name, params string[] arguments)
        {
            Run(cases, "water", name, world, commands, water,
                WithWords(["set", "water", "height"], arguments), ConsoleSnapshot);
        }

        // 106-120: the four corners of the classic set, and the switch's missing
        // `default:` — 4, -1 and the maximum all assign nothing and still run
        // 122-124, which is the one thing that separates this handler from
        // `SetEstateTerrainBaseTexture`'s `default: return;` (656-657).
        SetTexture("corner0", "0", Id(1));
        SetTexture("corner1", "1", Id(2));
        SetTexture("corner2", "2", Id(3));
        SetTexture("corner3", "3", Id(4));
        SetTexture("corner4", "4", Id(1));
        SetTexture("corner_negative", "-1", Id(1));
        SetTexture("corner_max", int.MaxValue.ToString(CultureInfo.InvariantCulture), Id(1));
        // 227-254: the classic property replaces a zero id with the region's
        // default. Both viewer paths return on a zero UUID first (637-638), so
        // this is the console's alone.
        SetTexture("zero_uuid", "0", UUID.Zero.ToString());
        SetTexture("zero_uuid_hyphenless", "3", new string('0', 32));
        // 257-282: the PBR property has no substitution, so the same nil stays
        // nil where the classic set would have taken the default.
        SetPbr("corner0", "0", Id(1));
        SetPbr("corner3", "3", Id(4));
        SetPbr("corner4", "4", Id(1));
        SetPbr("zero_uuid", "0", UUID.Zero.ToString());
        // 93-94 parse the two coordinates before the filter at 96-99, so a bad
        // one throws whatever the other says and whatever the region is.
        SetTexture("bad_x", "0", Id(1), "abc");
        SetTexture("bad_y", "0", Id(1), MatchX, "abc");
        SetTexture("x_overflow", "0", Id(1), "2147483648");
        // 96-99: a coordinate that does not name this region does nothing at
        // all, and -1 wildcards.
        SetTexture("x_mismatch", "0", Id(1), OtherX);
        SetTexture("y_mismatch", "0", Id(1), MatchX, OtherY);
        SetTexture("x_match", "0", Id(1), MatchX, MatchY);
        SetTexture("x_wildcard", "-1", Id(1), "-1", MatchY);
        SetTexture("both_wildcard", "2", Id(3), "-1", "-1");
        // 100-101: the corner and the id are parsed inside the filter, so on a
        // region these coordinates do not name a bad corner is not an error.
        SetTexture("bad_corner_off_region", "abc", Id(1), OtherX);
        SetTexture("bad_uuid_off_region", "0", "not-a-uuid", OtherX);
        SetTexture("bad_corner", "abc", Id(1));
        SetTexture("corner_overflow", "2147483648", Id(1));
        SetTexture("corner_space", " 2 ", Id(3));
        // 101: `UUID.Parse` reads its head and ignores the tail, takes a flat
        // spelling and leading spaces, and throws on a short or malformed head.
        SetTexture("uuid_with_tail", "0", Id(1) + "tail");
        SetTexture("uuid_flat", "1", "3c59f7fe9dc847f98aafa9dd1fbc3bef");
        SetTexture("uuid_upper", "2", "3C59F7FE-9DC8-47F9-8AAF-A9DD1FBC3BEF");
        SetTexture("uuid_leading_spaces", "3", "   " + Id(4));
        SetTexture("bad_uuid", "0", "not-a-uuid");
        SetTexture("short_uuid", "0", "3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3b");
        SetTexture("brace_uuid", "0", "{" + Id(1) + "}");
        // TB219: 91-92 read `args[3]` and `args[4]` before anything looks at
        // `args.Length`, so a short command throws. Question 19 of the plan is
        // what Ferroan prints instead.
        SetTexture("short_one_argument", "0");
        SetTexture("short_none");
        // Extra words are the console's own remainder and the handler never
        // reads past `args[6]`.
        SetTexture("extra_words", "1", Id(2), "-1", "-1", "extra", "words");

        // 128-165: the same handler over the PBR property, so the same rows that
        // decide the classic set decide this one and the two differences above
        // are the only ones worth a row.
        SetPbr("bad_corner", "abc", Id(1));
        SetPbr("bad_uuid", "0", "not-a-uuid");
        SetPbr("x_mismatch", "0", Id(1), OtherX);
        SetPbr("x_match", "3", Id(4), MatchX, MatchY);
        SetPbr("short_none");

        // 208-236: -1 is all four corners (210-219), 0 to 3 one corner, and any
        // other value the switch has no case for, which still runs 238-240.
        SetHeights("all_corners", "-1", "5.5", "66.25");
        SetHeights("corner0", "0", "11.5", "61.25");
        SetHeights("corner1", "1", "-20", "80");
        SetHeights("corner2", "2", "0", "0");
        SetHeights("corner3", "3", "12", "-3.5");
        SetHeights("corner4", "4", "1", "2");
        SetHeights("corner_negative_two", "-2", "1", "2");
        SetHeights("corner_max", int.MaxValue.ToString(CultureInfo.InvariantCulture), "1", "2");
        // The property's clamp, not the command's: -100 m and 4000 m
        // (`Constants.cs` 60-61).
        SetHeights("low_below", "0", "-5000", "10");
        SetHeights("low_above", "0", "5000", "10");
        SetHeights("high_above", "1", "10", "9e8");
        SetHeights("order_not_checked", "3", "90", "10");
        SetHeights("low_nan", "0", "NaN", "10");
        SetHeights("high_infinite", "1", "10", "1e400");
        // The group comma splits this command's own three conversions. 201 is
        // `int.Parse` under `NumberStyles.Integer`, which carries no
        // `AllowThousands` and so throws on `1,000` in the corner; 202-203's
        // `float.Parse(text, Culture.NumberFormatInfo)` and 177's
        // `double.Parse(text)` both take it, which the two rows below and the
        // water rows below measure. `console parse int|single|double [1,000]`
        // records the three answers.
        SetHeights("min_group_comma", "0", "1,000", "10");
        SetHeights("max_group_comma", "0", "10", "1,000");
        SetHeights("bad_min", "0", "abc", "10");
        SetHeights("bad_max", "0", "10", "abc");
        SetHeights("empty_min", "0", "", "10");
        // 192-193 read the two heights as strings and 202-203 parse them inside
        // the filter, so a bad height on a region these coordinates do not name
        // is not an error and nothing happens.
        SetHeights("bad_min_off_region", "0", "abc", "10", OtherX);
        SetHeights("x_mismatch", "0", "1", "2", OtherX);
        SetHeights("x_match", "2", "1", "2", MatchX, MatchY);
        SetHeights("short_two_arguments", "0", "1");
        SetHeights("short_none");

        // 166-188: the command saves the number it was given. 181 assigns and
        // the property clamps to `Constants.MinWaterHeight` and
        // `MaxWaterHeight` — 0 m and 8000 m (`Constants.cs` 62-63) — so the
        // viewer panel's 100 m (`EstateManagementModule.cs` 67, applied at 730)
        // is not here, and 747-748's `SetWaterLevel` is not called: the water
        // rows carry no physics level, which is what Q622's `water260` group
        // records for the viewer path.
        SetWater("twenty", "20");
        SetWater("hundred", "100");
        SetWater("above_the_panel_maximum", "250");
        SetWater("far_above_the_panel_maximum", "7999");
        SetWater("below_zero", "-5");
        SetWater("above_the_property_maximum", "9000");
        SetWater("at_the_property_maximum", "8000");
        SetWater("zero", "0");
        SetWater("group_comma", "1,000");
        SetWater("double_group_comma", "1,234.5");
        SetWater("leading_comma", ",100");
        SetWater("exponent", "1e2");
        SetWater("nan", "NaN");
        SetWater("infinite", "1e400");
        SetWater("negative_zero", "-0");
        SetWater("bad_height", "abc");
        SetWater("empty_height", "");
        SetWater("bad_x", "20", "abc");
        SetWater("x_mismatch", "20", OtherX);
        SetWater("y_mismatch", "20", MatchX, OtherY);
        SetWater("x_match", "33", MatchX, MatchY);
        SetWater("short_none");

        ConsoleShowCases(cases, show);
        ConsoleParseCases(cases);
    }

    /// The five handlers are `protected` (`EstateManagementCommands.cs` 89, 128,
    /// 166, 189, 245), so reflection is the only way to run them and the way
    /// Q724's covenant rows already reach a private one.
    static MethodInfo ConsoleHandler(string name)
    {
        MethodInfo? method = typeof(EstateManagementCommands).GetMethod(
            name, BindingFlags.NonPublic | BindingFlags.Instance);
        if (method is null)
            throw new InvalidOperationException($"{name} was not found on EstateManagementCommands");
        return method;
    }

    /// The word array the console's `Parser.Parse` would have produced for a
    /// command line, registered words first, because `CommandConsole.Resolve`
    /// hands the delegate the whole array and the handlers index it from
    /// `args[3]` (91-94). A `null` word is an argument the line did not carry,
    /// which is what `args.Length > 5` tests.
    static string[] Words(params string?[] words)
    {
        List<string> kept = new();
        foreach (string? word in words)
        {
            if (word is not null)
                kept.Add(word);
        }
        return kept.ToArray();
    }

    /// A command's registered words followed by the arguments the line carried,
    /// which is the array `CommandConsole.Resolve` hands the delegate
    /// (`CommandConsole.cs` 476-491): the handlers index it from `args[3]`
    /// (91-94) and `estate show` ignores it entirely (245-263).
    static string[] WithWords(string[] head, string[] arguments) => head.Concat(arguments).ToArray();

    /// One handler call on a fresh seeded settings object, with the three tail
    /// steps counted. `command` is the word array and `snapshot` reads the
    /// settings the call left.
    static void Run(
        List<string> cases,
        string group,
        string name,
        World world,
        EstateManagementCommands commands,
        MethodInfo handler,
        string[] command,
        Func<RegionSettings, string> snapshot)
    {
        var settings = TerrainSeed();
        // The water height the console's water command assigns, seeded away from
        // the property's 20 so a row that assigned nothing is tellable from one
        // that wrote the seed back.
        settings.WaterHeight = 33;
        world.Scene.RegionInfo.RegionSettings = settings;

        // The tail in order and not only counted. The row's close names three
        // steps and their sequence — "save, region-info change, handshake"
        // (122-124, 160-162, 183-185, 238-240) — and three counts would leave a
        // handler that fanned out before it saved matching every row, which is
        // the one thing that tells this path apart from the (260) water one's
        // 753-before-754.
        var tail = new List<string>();
        int saves = 0;
        RegionSettings.SaveDelegate onSave = _ =>
        {
            saves++;
            tail.Add("save");
        };
        settings.OnSave += onSave;
        int changes = 0;
        ChangeDelegate onChange = _ =>
        {
            changes++;
            tail.Add("trigger");
        };
        world.Estate.OnRegionInfoChange += onChange;

        // One client in the scene's manager, so `sendRegionHandshakeToAll`'s
        // walk over `Scene.ForEachClient` has something to reach. It is put in
        // and taken out per row: the manager is the scene's and a later group
        // would otherwise see a viewer that is not there.
        int handshakes = 0;
        UUID clientId = UUID.Parse("00000000-0000-0000-0000-0000000000e1");
        IPEndPoint clientEndPoint = new(IPAddress.Loopback, 50001);
        IClientAPI client = InputProxy.For<IClientAPI>((member, arguments) =>
        {
            switch (member)
            {
                case "get_AgentId":
                    return clientId;
                case "get_RemoteEndPoint":
                    return clientEndPoint;
                case "SendRegionHandshake":
                    handshakes++;
                    tail.Add("handshake");
                    return null;
                default:
                    // `ClientManager.Add` and `Remove` read the two properties
                    // above and nothing else, and the walk calls the one method;
                    // any other member means the row reached further than this
                    // recording claims, which is a failure and not a no-op.
                    throw new NotSupportedException(member);
            }
        });
        ClientManager clients = SceneClients(world.Scene);
        if (!clients.Add(client))
            throw new InvalidOperationException("the recording client was not added to the scene");

        string outcome;
        try
        {
            handler.Invoke(commands, new object?[] { "Regions", command });
            outcome = "ok";
        }
        catch (Exception error)
        {
            Exception inner = error is TargetInvocationException tied ? tied.InnerException! : error;
            outcome = $"EX:{inner.GetType().Name}";
        }
        finally
        {
            clients.Remove(clientId);
            settings.OnSave -= onSave;
            world.Estate.OnRegionInfoChange -= onChange;
        }

        // The words the handler was given, past the registered prefix, so a
        // replay hands the decision the arguments the pin's own handler read and
        // not a transcription of them. Last in the row, because it is the one
        // field whose value could carry a separator.
        string args = string.Join("|", command.Skip(3).Select(Arg));
        cases.Add($"console {group} {name} -> {outcome} {snapshot(settings)} " +
            $"saves={saves} changes={changes} handshakes={handshakes} " +
            $"tail={string.Join(",", tail)} " +
            $"args={args}");
    }

    /// The scene's client manager. `SceneBase` declares it `protected readonly`
    /// (`SceneBase.cs` 107) and `Scene` exposes no accessor for it, while
    /// `ForEachClient` (5957-5960) walks it, so reflection is the way in.
    static ClientManager SceneClients(Scene scene)
    {
        FieldInfo? field = typeof(Scene).GetField(
            "m_clientManager", BindingFlags.NonPublic | BindingFlags.Instance);
        if (field is null)
            throw new InvalidOperationException("Scene has no m_clientManager field");
        if (field.GetValue(scene) is not ClientManager manager)
            throw new InvalidOperationException("Scene m_clientManager is not a ClientManager");
        return manager;
    }

    /// The sixteen terrain fields the four setters move, the water height the
    /// console's water command assigns and no other setter touches, in the pin's
    /// declaration order, with the invariant culture for the doubles.
    static string ConsoleSnapshot(RegionSettings settings)
    {
        return TerrainSnapshot(settings) +
            $" water={settings.WaterHeight.ToString("R", CultureInfo.InvariantCulture)}";
    }

    /// 245-263 on a scene that carries the pin's own user-management module.
    ///
    /// `EstateManagementModule.AddRegion` reads `IUserManagement` at 120 and
    /// stores it in `UserManager`, so a module registered after the estate
    /// module leaves it null and 260 throws; `SceneBase` keeps no removal for a
    /// registered interface, so this needs a scene of its own the way Q741's
    /// `DebugScene` does. `MainConsole.Instance` is a static the oracle process
    /// has not set, and 262 writes the report to it, so a recording
    /// `ICommandConsole` stands in and keeps the text — the untrimmed text, which
    /// is what `RemoteConsole.Output` stores in the scrollback entry
    /// (`RemoteConsole.cs` 222-252) and trims only on the copy it fires.
    ///
    /// The owner name is recorded on both legs of `GetUserName`
    /// (`UserManagementModule.cs` 399-404): the cache miss, which is
    /// `UnknownUMM2 <uuid>`, and a hit, which is `FirstName LastName`.
    static void ConsoleShowCases(List<string> cases, MethodInfo show)
    {
        var scene = new ShowWorld();
        var commands = new EstateManagementCommands(scene.Estate);
        UUID owner = scene.Scene.RegionInfo.EstateSettings.EstateOwner;

        // The estate name, id and region name the report prints, set so the row
        // records values and not only a shape.
        scene.Scene.RegionInfo.EstateSettings.EstateName = "Console Fixture Estate";
        scene.Scene.RegionInfo.EstateSettings.EstateID = 4321;
        scene.Scene.RegionInfo.RegionName = "ShowFixture";

        // 403: an id the module holds no user for, which is what a region that
        // has not loaded the owner answers.
        ShowCapture unknown = new();
        cases.Add(Show(commands, show, "unknown_owner", unknown));
        // The other leg of `GetUserName` (402): `FirstName + " " + LastName` for
        // an id the cache holds.
        scene.Users.AddUser(owner, "Estate", "Owner", "http://localhost/");
        ShowCapture known = new();
        cases.Add(Show(commands, show, "known_owner", known));

        cases.Add($"console show owner -> {owner} name={scene.Users.GetUserName(owner)}");
        cases.Add($"console show estate -> region={scene.Scene.RegionInfo.RegionName} " +
            $"id={scene.Scene.RegionInfo.EstateSettings.EstateID} " +
            $"name={scene.Scene.RegionInfo.EstateSettings.EstateName} " +
            $"location={scene.Scene.RegionInfo.RegionLocX},{scene.Scene.RegionInfo.RegionLocY}");
    }

    /// One `estate show` run against a recording console, with
    /// `MainConsole.Instance` put back whatever happens.
    static string Show(
        EstateManagementCommands commands,
        MethodInfo show,
        string label,
        ShowCapture capture)
    {
        ICommandConsole? previous = MainConsole.Instance;
        MainConsole.Instance = capture.Recorder();
        try
        {
            show.Invoke(commands, new object?[] { "Estates", Words("estate", "show") });
        }
        finally
        {
            MainConsole.Instance = previous;
        }
        return $"console show {label} -> {Escape(capture.Text)} calls={capture.Calls}";
    }

    /// A recording `ICommandConsole`: `ShowEstatesCommand` ends with
    /// `MainConsole.Instance.Output(report.ToString())` (262) and that one call
    /// is the whole observable. Any other member of the interface is a failure,
    /// not a no-op, so a row cannot pass on a call the recording did not see.
    sealed class ShowCapture
    {
        public string Text = "<unset>";
        public int Calls;

        public ICommandConsole Recorder()
        {
            ShowCapture capture = this;
            return InputProxy.For<ICommandConsole>((member, arguments) =>
            {
                if (member == "Output" && arguments is { Length: 1 } && arguments[0] is string text)
                {
                    capture.Calls++;
                    capture.Text = text;
                    return null;
                }
                throw new NotSupportedException(member);
            });
        }
    }

    /// One scene with the real estate module and the real user-management
    /// module, in the order `EstateManagementModule.AddRegion` needs them: it
    /// reads `IUserManagement` at 120 and stores it, so a module registered
    /// after it leaves `UserManager` null and 260 throws. `SceneBase` keeps no
    /// removal for a registered interface, so this is a scene of its own the way
    /// Q741's `DebugScene` is.
    sealed class ShowWorld
    {
        /// The pin's own user-management module, whose namespace the file does
        /// not import; `IUserManagement` itself is in `OpenSim.Framework`.
        public OpenSim.Region.CoreModules.Framework.UserManagement.UserManagementModule Users { get; }

        public Scene Scene { get; }
        public EstateManagementModule Estate { get; }

        /// The estate owner the report prints. It is not one of the two ids
        /// `Init` adds as a system user (`UserManagementModule.cs` 1346-1347),
        /// so the miss leg of `GetUserName` (403) is a miss and not the hit
        /// `AddSystemUser(UUID.Zero, "Unknown", "User")` would answer for a
        /// scene left on the default zero owner.
        public static readonly UUID Owner = UUID.Parse("00000000-0000-0000-0000-0000000000e2");

        public ShowWorld()
        {
            var helpers = new SceneHelpers();
            Scene = helpers.SetupScene("ShowFixture", ShowRegionId, 1000, 1000);
            Scene.RegionInfo.EstateSettings.EstateOwner = Owner;

            var users = new NoConsoleUsers();
            // 97 reads `config.Configs["Modules"]`, which an empty source has no
            // section for and so answers null, and 98 enables the module only
            // when that section names it. `BasicUserManagementModule` is the
            // module's own `Name` (113), which is also the default the lookup
            // would take had the section but no key.
            var config = new IniConfigSource(new StringReader(
                "[Modules]\nUserManagementModule = BasicUserManagementModule\n"));
            users.Initialise(config);
            // `RegionLoaded` (152-163) takes the scene's account service and a
            // test scene has none, while `GetUser` dereferences it at 1024 on
            // every leg — a cache miss and a resident whose names came with
            // their arrival alike. The stand-in answers the one lookup
            // `GetUserName` reaches with no account, which is what makes 1082
            // answer false for the miss and 1036-1037 answer true for the
            // resident; every other member is refused, so a row cannot pass on
            // a call the recording did not see.
            users.InstallAccountService(InputProxy.For<
                OpenSim.Services.Interfaces.IUserAccountService>((member, arguments) =>
                {
                    if (member == "GetUserAccount"
                        && arguments is { Length: 2 }
                        && arguments[0] is UUID
                        && arguments[1] is UUID)
                        return null;
                    throw new NotSupportedException(member);
                }));
            users.AddRegion(Scene);
            users.RegionLoaded(Scene);
            if (Scene.RequestModuleInterface<IUserManagement>() is not NoConsoleUsers)
                throw new InvalidOperationException("UserManagementModule did not register");
            Users = users;

            var estate = new EstateManagementModule();
            estate.Initialise(new IniConfigSource());
            estate.AddRegion(Scene);
            // `RegionLoaded` is what stores the `IUserManagement` 260 reads
            // (118-124); `AddRegion` does not, and the scene calls it only for
            // a module it loaded itself.
            estate.RegionLoaded(Scene);
            if (Scene.RequestModuleInterface<IEstateModule>() is not EstateManagementModule)
                throw new InvalidOperationException("EstateManagementModule did not register");
            if (!ReferenceEquals(estate.UserManager, users))
                throw new InvalidOperationException("the estate module did not take the user module");
            Estate = estate;
        }
    }

    /// The pin's user-management module with its console registration lifted
    /// out. `Initialise` (95-104) enables the module and calls `Init` (1344),
    /// which adds the two system users and then registers ten `Users` commands
    /// on `MainConsole.Instance` (1356 onward) — a static the oracle process has
    /// not set, so the registration throws a null reference before
    /// `GetUserName` is ever reached. Overriding that one method keeps
    /// `Initialise`, `Init`, `AddSystemUser`, `AddRegion` and `GetUserName`
    /// (399-404) the pin's own, which is the whole of what the two `show` rows
    /// read.
    sealed class NoConsoleUsers
        : OpenSim.Region.CoreModules.Framework.UserManagement.UserManagementModule
    {
        protected override void RegisterConsoleCmds() { }

        /// The account service the field is `protected` and `RegionLoaded` only
        /// fills from a scene that has one (156-157), so the subclass is the way
        /// in. See [`ShowWorld`] for what the stand-in answers.
        public void InstallAccountService(OpenSim.Services.Interfaces.IUserAccountService service)
        {
            m_userAccountService = service;
        }
    }

    static readonly UUID ShowRegionId = UUID.Parse("00000000-0000-0000-0000-000000000078");

    /// The four conversions the handlers run, on one text each, so the grammar is
    /// the pin's and not a reading of it. `int.Parse` (100, 139, 194-195, 201),
    /// `float.Parse` under `Culture.NumberFormatInfo` (202-203), `double.Parse`
    /// (177) and `UUID.Parse` (101, 140).
    static void ConsoleParseCases(List<string> cases)
    {
        string[] texts =
        {
            "0", "-1", "1", " 2 ", "+3", "007", "2147483647", "2147483648", "-2147483648",
            "-2147483649", "1.0", "1e3", "1,000", "1.000,5", "", " ", "abc", "5-", "--1",
            "1.5", "-1.5", "0.0", "-0.0", "9e8", "1e400", "-1e400", "NaN", "nan",
            "Infinity", "-Infinity", "inf", "∞", "-∞", " 5", "　5", "0000000000000000000010",
            "3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3bef",
            "3C59F7FE-9DC8-47F9-8AAF-A9DD1FBC3BEF",
            "3c59f7fe9dc847f98aafa9dd1fbc3bef",
            "3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3be",
            "3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3betail",
            "   3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3bef",
            "{3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3bef}",
            "00000000-0000-0000-0000-000000000000",
            "",
        };
        foreach (string text in texts)
        {
            cases.Add($"console parse int [{Escape(text)}] -> {ParseAnswer(() => int.Parse(text))}");
            cases.Add($"console parse single [{Escape(text)}] -> " +
                $"{ParseAnswer(() => float.Parse(text, Culture.NumberFormatInfo))}");
            cases.Add($"console parse double [{Escape(text)}] -> {ParseAnswer(() => double.Parse(text))}");
            cases.Add($"console parse uuid [{Escape(text)}] -> {ConvertUuid(() => UUID.Parse(text))}");
        }
    }

    /// One conversion's answer, or the exception the pin threw. A `float` and a
    /// `double` are spelled with the invariant culture and `"R"`, the same rank
    /// `TerrainSnapshot` uses, so a row is comparable across runs.
    ///
    /// The name is not `Convert`: this class already calls `System.Convert`
    /// hundreds of times for the (260) and coercion rows above, and a member
    /// named `Convert` in the same class is the name those lookups would resolve
    /// against.
    static string ParseAnswer(Func<object> action)
    {
        try
        {
            object value = action();
            return value switch
            {
                int integer => integer.ToString(CultureInfo.InvariantCulture),
                float single => single.ToString("R", CultureInfo.InvariantCulture),
                double number => number.ToString("R", CultureInfo.InvariantCulture),
                _ => value.ToString() ?? "null",
            };
        }
        catch (Exception error)
        {
            return $"EX:{error.GetType().Name}";
        }
    }

    static string ConvertUuid(Func<UUID> action)
    {
        try
        {
            return action().ToString();
        }
        catch (Exception error)
        {
            return $"EX:{error.GetType().Name}";
        }
    }

    /// One argument word as the `console` write rows record it, so a replay can
    /// hand the decision the words the pin's handler was given and not a
    /// transcription of them. `|` is the separator and cannot appear inside a
    /// word the rows carry; both it and a backslash are escaped here, and the
    /// Rust side re-joins and re-escapes what it parsed to prove the round trip.
    static string Arg(string text) => text.Replace("\\", "\\\\").Replace("|", "\\|");
}

/// The `IClientAPI` stand-in the covenant handler row runs against (Q724):
/// records the one id `SendEstateCovenantInformation` receives and refuses
/// every other member of the interface, so a handler that touched another
/// member — or read a field other than the covenant — fails the row loudly
/// instead of answering with a default. `DispatchProxy` creates it; the class
/// is public with the default constructor the creator requires.
public class CovenantRecorder : DispatchProxy
{
    public UUID? Seen;

    protected override object? Invoke(MethodInfo? targetMethod, object?[]? args)
    {
        if (targetMethod?.Name == "SendEstateCovenantInformation")
        {
            Seen = args is { Length: > 0 } && args[0] is UUID id ? id : throw new InvalidOperationException(
                "SendEstateCovenantInformation was called without a covenant id");
            return null;
        }
        throw new NotSupportedException(targetMethod?.Name ?? "null method");
    }
}

/// A dispatch proxy that routes every interface call to one handler, the
/// pattern tools/parcel-props-oracle uses to capture a call a module makes
/// into a client. Q717's `flags` group captures
/// `IClientAPI.SendRegionInfoToEstateMenu` that way: the estate module's
/// `HandleRegionInfoRequest` hands it the args the `RegionInfo` packet
/// carries, and any other call on the interface is a failure, not a silent
/// no-op.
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
