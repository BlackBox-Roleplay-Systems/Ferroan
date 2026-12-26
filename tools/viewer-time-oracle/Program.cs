// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q569e (P5.80e) viewer time: the recording of the pin's own
// EnvironmentModule.UpdateEnvTime (EnvironmentModule.cs 931-939),
// UpdateClientsSunTime (941-984) and OnAvatarEnteringNewParcel (916-929) at
// Pin10 7dbaf74dd6d4c520d31875b7e37a31fade29323a, over a real client stack.
//
// Unlike the environment-module oracle, which drives the module against a bare
// Scene and fake collaborators, this one admits real viewers through the circuit
// path ClientStackHelpers uses, so the walk at 948 runs over real ScenePresence
// objects and each packet leaves through the pin's own LLClientView.SendViewerTime
// (LLClientView.cs 3350-3365). TestLLUDPServer records what the server would send
// instead of sending it, so the recording carries the packet the pin built, the
// throttle category it was routed on and its bytes.
//
// Five things about the recording are worth reading before the fixture.
//
// The walk is driven through the region's event manager and not by calling the
// module's private methods. RegionLoaded subscribes UpdateEnvTime to OnFrame
// (208) and OnAvatarEnteringNewParcel to the same manager (209), so each step
// raises EventManager.TriggerOnFrame() or
// EventManager.TriggerAvatarEnteringNewParcel(sp, localLandID, regionID) and the
// pin dispatches to its own handler. A step that produced no packet because the
// subscription was never made is therefore distinguishable from one that produced
// none because a gate closed: the first logs an EventManager failure row and the
// second does not, and the fixture records both the rows and the packet count.
//
// The day fraction is frozen. GetDayFractionTime (1013-1018) reads
// Util.UnixTimeSinceEpochSecs inside the method and has no seam, so a case cannot
// name the instant it wants. It names the fraction instead: with DayLength at
// int.MaxValue the modulus at 1016 never reduces, the quotient is
// (now + DayOffset) / DayLength, and DayOffset - an int, so it reaches about 2.1e9
// seconds either way - puts it where the case wants. The offset is computed
// against the seconds read at that moment, so the residue is the case's target
// plus whatever fraction of a second has passed; at DayLength 2.1e9 a whole
// second moves the quotient by 4.7e-10, which is four orders of magnitude below
// the f32 spacing of any target this tool records, so the float the module sees is
// the target's. Every case proves that rather than asserting it: the tool reads
// GetDayFractionTime for the viewer's chosen environment once before the step and
// once after and requires the two to be the same float, and a case whose window
// moved fails the run instead of recording a number nobody can replay. The
// recorded float, not the target, is what the Rust replay consumes.
//
// The gate is set, not waited for. m_framets (73) is written through reflection to
// the delta the step names, so 2.5 s is a number in the fixture and not a wall
// clock the run has to survive. The exact boundary is not witnessable this way -
// the pin re-reads Util.GetTimeStamp at 933 - so the two cases either side of it
// are 2.4 and 2.6 and the fixture says so.
//
// Which environment answered is recorded by identity, not by re-derivation:
// Choose reproduces 953-957 - the pin's null test on sp.Environment, else
// GetEnvironment(x, y) - and then names which of the pin's four answers the
// object it got back is, by reference equality against the three this rig
// holds. The case's own witness is still the phase the packet carries.
//
// The wire framing is not re-witnessed here. fixtures/oracle/manifest.json already
// carries packet/SimulatorViewerTimeMessage.bin, a 54-byte datagram the OpenMetaverse
// library built for the template's `SimulatorViewerTimeMessage Low 150 Trusted
// Unencoded` row, tools/reference-oracle/Packets.cs 93-105 proves that wire equals
// this packet class's own ToBytes, and crates/ferroan-protocol's oracle test
// re-encodes every one of those captures byte for byte. What this recording adds is
// the half that file cannot reach: the six field values the pin's SendViewerTime
// writes, the two header flags it sets, the category it routes on, and the phase the
// module computed for it.
//
// The one byte comparison it does make is the `wire` section: the same class's
// ToBytes for every phase the walk reached, with UsecSinceStart pinned to zero so
// the recording repeats, and the Rust replay compares its own encoding of the same
// message against those bytes. The six-byte transport header is left out of that
// comparison on purpose — zero-coding and reliability are the send path's decision,
// not the packet's, and the walk records the pin's two header bits as fields.
//
// usage: ViewerTimeOracle generate|verify <directory> --revision <40 hex>

using System.Net;
using System.Reflection;
using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.Extensions.Logging;
using Nini.Config;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.World.LightShare;
using OpenSim.Region.CoreModules.World.Land;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Tests.Common;

namespace Ferroan.ViewerTimeOracle;

static class Program
{
    static readonly UUID RegionId = new("11111111-1111-1111-1111-111111111111");

    const string ModuleCategory = "OpenSim.Region.CoreModules.World.LightShare.EnvironmentModule";

    /// <summary>
    /// The day length that freezes the fraction: <see cref="int.MaxValue"/>
    /// seconds, past any instant since the epoch, so the modulus at
    /// <c>EnvironmentModule.cs</c> 1016 never reduces and the offset alone places
    /// the quotient. Recorded in the fixture head so a reader knows why the cases'
    /// targets are the floats they are.
    /// </summary>
    const int FrozenDayLength = int.MaxValue;

    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: ViewerTimeOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        // Resolved before the working directory moves, because the argument is
        // relative to the repository root and the fixture is written there.
        string path = Path.GetFullPath(Path.Combine(args[1], "walk.json"));
        // The test scene's service connectors load their plugin dlls by bare
        // name - SceneHelpers.cs 261 names OpenSim.Services.InventoryService.dll
        // - and ServerUtils.LoadPlugin's Assembly.LoadFrom resolves that against
        // the working directory, which the runner leaves at the repository root.
        // The dll is beside this executable, so the run moves there first, as
        // object-buy-oracle and dynamic-texture-blend-oracle do for the same
        // SceneHelpers constructor.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        // A circuit's presence is created on the fire-and-forget path, so the
        // default mode hands it to a thread and GetScenePresence answers null
        // before it lands. The regression mode runs it on this thread, as
        // object-buy-oracle and the other admission oracles do, and the rig's
        // viewers exist by the time the first step is read.
        var previousFire = Util.FireAndForgetMethod;
        Util.FireAndForgetMethod = FireAndForgetMethod.RegressionTest;
        try
        {
            return Record(args, path);
        }
        finally
        {
            Util.FireAndForgetMethod = previousFire;
        }
    }

    static int Record(string[] args, string path)
    {
        var logs = new LogRecorder();
        LoggerProvider.LoggerFactory = logs;
        RigSpec[] rigs = RigSpecs();
        var observed = new JsonArray();
        foreach (RigSpec rig in rigs)
        {
            try
            {
                observed.Add(Observe(rig, logs));
            }
            catch (Exception error)
            {
                Console.Error.WriteLine($"viewer-time: rig {rig.Name} failed: {error}");
                return 1;
            }
        }
        var fixture = new JsonObject
        {
            ["revision"] = args[3],
            ["region_id"] = RegionId.ToString(),
            ["module"] = ModuleCategory,
            ["gate_seconds"] = 2.5,
            ["frozen_day_length"] = FrozenDayLength,
            ["rigs"] = observed,
        };
        string json = fixture.ToJsonString(new JsonSerializerOptions { WriteIndented = true })
            .ReplaceLineEndings("\n") + "\n";
        if (args[0] == "generate")
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            File.WriteAllText(path, json);
            Console.WriteLine($"viewer-time: {rigs.Length} rigs generated into {path} on {Runtime}");
            return 0;
        }
        if (!File.Exists(path))
        {
            Console.Error.WriteLine($"viewer-time: missing fixture {path}");
            return 1;
        }
        string difference = Verify(File.ReadAllText(path), fixture);
        if (difference is not null)
        {
            Console.Error.WriteLine($"viewer-time: fixture differs from the pinned observation: {difference}");
            return 1;
        }
        Console.WriteLine($"viewer-time: {rigs.Length} rigs {args[0]} passed on {Runtime}");
        return 0;
    }

    static string Runtime =>
        $"{System.Runtime.InteropServices.RuntimeInformation.FrameworkDescription}, "
        + System.Runtime.InteropServices.RuntimeInformation.OSArchitecture;

    // ----------------------------------------------------------------- the rigs

    /// <summary>
    /// The seven rigs, in fixture order. Each builds one region and admits its
    /// viewers once; the steps then run against it in order, which is what keeps
    /// the gate cases honest - the same region answers a closed gate and then an
    /// open one.
    /// </summary>
    static RigSpec[] RigSpecs() =>
    [
        new()
        {
            Name = "branches",
            EstateOverride = true,
            LandObjects = true,
            PresetDefault = true,
            Viewers =
            [
                // The four branches of the remap at 970-977, the boundary the
                // first branch takes (<= 0.25f), and the advanced form. The
                // targets are 0.10 and 0.25 (branch one), 0.30 (branch four),
                // 0.50 and 0.70 (branch three), 0.90 (branch two), and 0.50 for
                // the viewer whose handshake carries 0x8000.
                //
                // One cell each, and 128 m apart so the cell keys differ: the
                // region's and the module's environments are one object for the
                // whole region, so a per-viewer day fraction can only arrive
                // through 999's land answer, and two viewers on one cell would
                // share it (Claim refuses the collision).
                new() { Name = "low", Target = 0.10, X = 128f },
                new() { Name = "quarter", Target = 0.25, X = 256f },
                new() { Name = "fourth", Target = 0.30, X = 384f },
                new() { Name = "third", Target = 0.50, X = 512f },
                new() { Name = "upper-third", Target = 0.70, X = 640f },
                new() { Name = "high", Target = 0.90, X = 768f },
                new() { Name = "advanced", Target = 0.50, Handshake = 0x8000, X = 896f },
            ],
            Steps =
            [
                // 3.0 and 2.6 open the gate at 934, 0.0 and 2.4 do not, and the
                // last step leaves the clock where the previous one set it, so the
                // gate is closed on the spot.
                new() { Name = "gate-open", FrametsDelta = 3.0 },
                new() { Name = "gate-closed", FrametsDelta = 0.0 },
                new() { Name = "gate-below", FrametsDelta = 2.4 },
                new() { Name = "gate-above", FrametsDelta = 2.6 },
                new() { Name = "gate-again" },
            ],
        },
        new()
        {
            Name = "skips",
            EstateOverride = true,
            PresetDefault = true,
            Viewers =
            [
                // 950's three presences, then the child agent ForEachRootScenePresence
                // filters (SceneGraph.cs 1449-1466). All five fall through to the
                // module's default, so they share one frozen fraction and the case is
                // only about who is walked at all.
                new() { Name = "root" },
                new() { Name = "deleted", Deleted = true },
                new() { Name = "in-transit", InTransit = true },
                new() { Name = "npc", Npc = true },
                new() { Name = "child", Child = true },
            ],
            Steps = [new() { Name = "gate-open", FrametsDelta = 3.0 }],
        },
        new()
        {
            Name = "lookup-land",
            EstateOverride = true,
            LandObjects = true,
            PresetDefault = true,
            Viewers =
            [
                // 997-1004's three answers, and 954's left side. "cell" stands on a
                // cell whose LandData carries an environment, "bare-cell" on a cell
                // that carries none so the lookup reaches the region's - which is
                // null here - and then the module's default, and "own" carries
                // sp.Environment, which 954's test takes before either. The three
                // stand on three cells: a viewer with no target claims none, so
                // "bare-cell" and "cell" would share one if they shared a position.
                new() { Name = "cell", Target = 0.42, X = 128f },
                new() { Name = "bare-cell", X = 256f },
                new() { Name = "own", OwnEnvironment = true, Target = 0.40, X = 384f },
            ],
            Steps = [new() { Name = "gate-open", FrametsDelta = 3.0 }],
        },
        new()
        {
            Name = "lookup-region",
            EstateOverride = true,
            LandObjects = true,
            RegionEnvironment = true,
            Viewers = [new() { Name = "region" }],
            Steps = [new() { Name = "gate-open", FrametsDelta = 3.0 }],
        },
        new()
        {
            Name = "no-viewer-cache",
            EstateOverride = true,
            ViewerCache = false,
            LandObjects = true,
            PresetDefault = true,
            Viewers =
            [
                // GetViewerCaps (LLClientView.cs 13746-13753) hands the handshake
                // flags back raw only while the server supports the viewer cache
                // (394, assigned at 558 from LLUDPServer.SupportViewerObjectsCache,
                // 361, default true); with it off the answer is (flags & 4) | 2,
                // which masks 0x8000 away. So an advanced viewer on a region without
                // the cache is told the legacy form. The two stand on two cells so
                // the two packets carry two different fractions and the masked one
                // cannot be read as the legacy one by accident.
                new() { Name = "advanced-masked", Target = 0.50, Handshake = 0x8000, X = 128f },
                new() { Name = "legacy", Target = 0.70, X = 256f },
            ],
            Steps = [new() { Name = "gate-open", FrametsDelta = 3.0 }],
        },
        new()
        {
            Name = "reset",
            EstateOverride = true,
            PresetDefault = true,
            Viewers = [new() { Name = "root" }],
            Steps =
            [
                // 205-206: the clock goes 100 s back so the gate is open, then
                // RegionLoaded runs again, writes m_framets = 0 and calls
                // UpdateEnvTime inline, so the reset fires the delivery on the spot
                // rather than 2.5 s from now. The last step leaves the clock where
                // the reset set it and is therefore closed.
                new() { Name = "preset", FrametsDelta = 100.0 },
                new() { Name = "closed", FrametsDelta = 0.0 },
                new() { Name = "reset-on-load", SecondLoad = true },
                new() { Name = "after-reset" },
            ],
        },
        new()
        {
            Name = "entry",
            EstateOverride = false,
            PresetDefault = true,
            Viewers =
            [
                new() { Name = "legacy" },
                new() { Name = "advanced", Handshake = 0x8000 },
                new() { Name = "npc", Npc = true },
                new() { Name = "own", OwnEnvironment = true, Target = 0.40 },
            ],
            Steps =
            [
                // 921 first, off: nothing is raised for anybody, whichever viewer is
                // asked about.
                new() { Name = "estate-off", Entry = true },
                // Then the same four with 921 open. 918 takes the NPC and the viewer
                // with its own environment, and 926 takes the advanced one, so only
                // the legacy viewer is left for 928.
                new() { Name = "estate-on", Entry = true, EstateOverride = true },
            ],
        },
    ];

    sealed class RigSpec
    {
        public string Name { get; set; }
        public bool EstateOverride { get; set; }

        /// <summary>
        /// Whether 999's <c>GetLandObject</c> answers a land object at all. Without
        /// it every viewer falls through to 1003, so a rig that gives a viewer a day
        /// fraction and not this flag would quietly record the wrong environment.
        /// </summary>
        public bool LandObjects { get; set; }
        public bool RegionEnvironment { get; set; }

        /// <summary>
        /// Whether the module's default is frozen before <c>RegionLoaded</c> runs.
        /// 170 is <c>m_DefaultEnv ??= new ViewerEnvironment()</c>, so a rig that
        /// leaves it null gets the pin's own 14400/57600 default, whose day fraction
        /// moves at 1/14400 per second and so differs between two readings of one
        /// step. Six of the seven rigs preset, whether or not a viewer reaches the
        /// default; <c>lookup-region</c> is the exception, and it turns the preset off
        /// on purpose: it gives the region an environment of its own, so 1003's
        /// <c>??</c> can only answer that one and the case cannot pass on the
        /// default's fraction instead.
        /// </summary>
        public bool PresetDefault { get; set; }
        public bool ViewerCache { get; set; } = true;
        public ViewerSpec[] Viewers { get; set; } = [];
        public StepSpec[] Steps { get; set; } = [];

        /// <summary>
        /// Whether any of this rig's steps runs the frame walk. A rig whose every
        /// step is an <see cref="StepSpec.Entry"/> step raises the parcel-entry
        /// handler only, and that handler queues a refresh event and sends no
        /// packet at all, so its <c>wire</c> is honestly empty. The guard in
        /// <see cref="Wire"/> exists to catch a walk that silently reached nobody -
        /// a child agent the root filter dropped, an exception SceneGraph.cs
        /// 1457-1464 swallowed - and must not fire on a rig that never walked.
        /// </summary>
        public bool Walks => Steps.Any(step => !step.Entry);
    }

    sealed class ViewerSpec
    {
        public string Name { get; set; }
        public uint Handshake { get; set; }

        /// <summary>
        /// The day fraction this viewer's environment freezes to. On a rig with
        /// <c>LandObjects</c> the environment is frozen onto the viewer's own cell,
        /// so 999-1003 answers it for that viewer alone; with <c>OwnEnvironment</c>
        /// it is frozen onto the presence instead.
        /// </summary>
        public double? Target { get; set; }
        public bool Deleted { get; set; }
        public bool InTransit { get; set; }
        public bool Npc { get; set; }
        public bool Child { get; set; }

        /// <summary>
        /// Set the presence's own <c>Environment</c> (954's left side) rather than
        /// letting the lookup answer. The port has no counterpart to read; the case
        /// records what the pin prefers so the divergence is measured and not
        /// assumed.
        /// </summary>
        public bool OwnEnvironment { get; set; }

        /// <summary>
        /// Where the viewer stands, and so which cell 999 is asked about. Two
        /// viewers claiming one cell is a failure rather than a last write wins
        /// (see <c>Claim</c>), so a rig that gives one cell an environment gives
        /// every viewer on it a position of its own.
        /// </summary>
        public float X { get; set; } = 128f;
        public float Y { get; set; } = 128f;
    }

    sealed class StepSpec
    {
        public string Name { get; set; }

        /// <summary>
        /// <c>m_framets</c> is set to <c>Util.GetTimeStamp() - this</c> before the
        /// step runs. Null leaves the clock where the previous step left it.
        /// </summary>
        public double? FrametsDelta { get; set; }
        public bool SecondLoad { get; set; }
        public bool Entry { get; set; }

        /// <summary>
        /// Whether 921 reads true for this step. Null leaves the estate settings as
        /// the rig set them; a value writes them before the step runs.
        /// </summary>
        public bool? EstateOverride { get; set; }
    }

    // ------------------------------------------------------------------ one rig

    static JsonObject Observe(RigSpec rig, LogRecorder logs)
    {
        ResetStaticDefault();
        using var world = new World(rig, logs);
        JsonObject rigNode = world.Describe(rig.Name);
        var steps = new JsonArray();
        foreach (StepSpec step in rig.Steps)
            steps.Add(world.Run(step, logs));
        rigNode["steps"] = steps;
        rigNode["wire"] = Wire(world.Phases, world.trace, rig.Walks);
        return rigNode;
    }

    /// <summary>
    /// The packet's own bytes at every phase the walk reached, with
    /// <c>UsecSinceStart</c> pinned to zero because it is the one field a run
    /// cannot repeat. Everything else is <c>SendViewerTime</c>'s own assignment:
    /// the direction and the angular velocity are the <c>Vector3.Zero</c> both
    /// call sites pass (966, 982, assigned to the field at 3355), the two
    /// constants are the literals at 3359 and 3360, the header bits are 3362 and
    /// 3363, and the phase is the one the module computed.
    ///
    /// <c>ToBytes</c> is the packet's framing and not a datagram on the wire: the
    /// transport header, the message number and the body. Zero-coding happens
    /// later, in the send path, so the bytes recorded here are the raw form and
    /// the Rust replay compares the body they carry.
    ///
    /// <paramref name="walks"/> is <see cref="RigSpec.Walks"/>: false for the rig
    /// whose every step is a parcel entry, and then an empty array is the answer
    /// rather than a failure.
    /// </summary>
    static JsonArray Wire(List<float> phases, List<string> trace, bool walks)
    {
        var array = new JsonArray();
        foreach (float phase in phases.Distinct().OrderBy(value => value))
        {
            SimulatorViewerTimeMessagePacket packet =
                (SimulatorViewerTimeMessagePacket)Packet.BuildPacket(
                    PacketType.SimulatorViewerTimeMessage);
            packet.TimeInfo.UsecSinceStart = 0;
            packet.TimeInfo.SunDirection = Vector3.Zero;
            packet.TimeInfo.SunPhase = phase;
            packet.TimeInfo.SunAngVelocity = Vector3.Zero;
            packet.TimeInfo.SecPerDay = 14400;
            packet.TimeInfo.SecPerYear = 158400;
            packet.Header.Reliable = false;
            packet.Header.Zerocoded = true;
            byte[] bytes = packet.ToBytes();
            array.Add(new JsonObject
            {
                ["sun_phase"] = phase,
                ["sun_phase_bits"] = BitConverter.SingleToInt32Bits(phase),
                ["length"] = bytes.Length,
                ["header_hex"] = Convert.ToHexString(bytes, 0, 6),
                ["bytes_hex"] = Convert.ToHexString(bytes),
            });
        }
        if (walks && array.Count == 0)
            throw new InvalidOperationException(
                "the walk sent no packet, so no bytes were recorded; the steps ran as "
                + string.Join("; ", trace));
        return array;
    }

    /// <summary>
    /// <c>m_DefaultEnv</c> (60) is static in the pin, so one rig's default
    /// environment would be the next rig's before its own load had answered.
    /// </summary>
    static void ResetStaticDefault() => SetStaticDefault(null);

    static ViewerEnvironment StaticDefault() =>
        (ViewerEnvironment)DefaultField().GetValue(null);

    static void SetStaticDefault(ViewerEnvironment environment) =>
        DefaultField().SetValue(null, environment);

    static FieldInfo DefaultField() =>
        typeof(EnvironmentModule).GetField(
            "m_DefaultEnv", BindingFlags.Static | BindingFlags.NonPublic)
        ?? throw new InvalidOperationException("EnvironmentModule.m_DefaultEnv is missing");

    // -------------------------------------------------------------------- world

    /// <summary>
    /// One region, its module and the viewers admitted through the circuit path.
    /// </summary>
    sealed class World : IDisposable
    {
        readonly SceneHelpers helpers;
        readonly RigSpec rig;
        readonly List<(string Name, UUID Agent, ScenePresence Presence)> admitted = new();
        /// <summary>
        /// The cell each viewer stands on and the frozen environment it carries.
        /// 997-1004's three answers differ per viewer through the first alone -
        /// the region's and the module's are one object for the whole region - so
        /// a rig that names a day fraction per viewer names one per cell. The
        /// cell's environment is the pin's own <c>LandData.Environment</c>
        /// (<c>LandData.cs</c> 744), which is the parcel's environment the port's
        /// <c>get_environment_at</c> parses out of the cell.
        /// </summary>
        readonly Dictionary<(int X, int Y), ViewerEnvironment> landEnvironments = new();
        readonly List<(int Interpolate, UUID Agent)> refreshes = new();

        /// <summary>
        /// Every phase the walk sent, in send order. The `wire` section replays
        /// these through the packet class with the wall-clock field pinned, so the
        /// bytes a viewer receives at each time of day are recorded from the same
        /// run that recorded their values.
        /// </summary>
        public List<float> Phases { get; } = new();
        /// <summary>
        /// One line per step: what the step was, how many clients the region held,
        /// how many packets and refreshes it produced and what it logged. The walk
        /// at 948 runs each viewer's body inside a try/catch that logs and moves on
        /// (SceneGraph.cs 1457-1464), so a step that sent nothing because an
        /// exception was swallowed looks exactly like one whose gate closed until
        /// this is read; <see cref="Wire"/> puts it in the failure it raises when
        /// no rig reached a packet at all.
        /// </summary>
        internal readonly List<string> trace = new();
        uint circuit = 810000;
        int sessions;
        ViewerEnvironment regionEnv;

        public Scene Scene { get; }
        public TestLLUDPServer Server { get; }
        public EnvironmentModule Module { get; }

        public World(RigSpec rig, LogRecorder logs)
        {
            this.rig = rig;
            helpers = new SceneHelpers();
            Scene = helpers.SetupScene("ViewerTime", RegionId, 1000, 1000);
            Scene.RegionInfo.EstateSettings.AllowEnvironmentOverride = rig.EstateOverride;

            // RegionLoaded reads four collaborators off the scene at 123-149 and
            // switches itself off if any is missing, so all four are answered here.
            // The estate module is answered only for its null check - the entry
            // handler at 921 reads the estate settings, not the module - and the
            // queue is the one 928 posts to. The land channel is the rig's own
            // TestLandChannel with its two GetLandObject overloads wrapped, so
            // everything else the scene asks of it still reaches the real one.
            Scene.RegisterModuleInterface<IEstateModule>(InputProxy.For<IEstateModule>(
                (m, _) => throw Unexpected("IEstateModule", m)));
            Scene.RegisterModuleInterface<IEventQueue>(InputProxy.For<IEventQueue>((m, a) =>
            {
                if (m != "WindlightRefreshEvent")
                    return Unexpected("IEventQueue", m);
                refreshes.Add(((int)a[0], (UUID)a[1]));
                return null;
            }));
            TestLandChannel real = (TestLandChannel)Scene.LandChannel;
            Scene.LandChannel = InputProxy.For<ILandChannel>((m, a) =>
            {
                if (m == "GetLandObject" && a is { Length: 2 } && a[0] is float x)
                    return LandAnswer(x, (float)a[1]);
                return Forward(real, m, a);
            });

            Server = ClientStackHelpers.AddUdpServer(Scene);
            // Read at LLClientView's construction (558), so it is set before the
            // first viewer is admitted.
            Server.SupportViewerObjectsCache = rig.ViewerCache;
            Module = new EnvironmentModule();
            var caps = new IniConfigSource();
            IConfig config = caps.AddConfig("ClientStack.LindenCaps");
            config.Set("Cap_EnvironmentSettings", "localhost");
            Module.Initialise(caps);
            if (!Enabled(Module))
                throw new InvalidOperationException("the module did not enable on the localhost cap");
            Module.AddRegion(Scene);
            if (rig.PresetDefault)
                SetStaticDefault(Frozen(0.68));
            logs.Clear();
            Module.RegionLoaded(Scene);
            if (!Enabled(Module))
                throw new InvalidOperationException(
                    "the module disabled during RegionLoaded: " + string.Join("; ", logText(logs)));
            // 172-197 runs inside RegionLoaded and writes RegionEnvironment, so a
            // region environment is set after the load and not before.
            if (rig.RegionEnvironment)
                Scene.RegionEnvironment = regionEnv ??= Frozen(0.55);

            foreach (ViewerSpec spec in rig.Viewers)
                Admit(spec);
        }

        /// <summary>
        /// <c>ClientStackHelpers.AddChildClient</c> with a distinct remote endpoint
        /// per viewer, as the viewer-cache oracle's rig does: the helper hard-codes
        /// 127.0.0.1:999 and the UDP server keys a client by that endpoint, so a
        /// second viewer through it gets no presence of its own.
        /// </summary>
        void Admit(ViewerSpec spec)
        {
            var agent = AgentId(spec.Name);
            var session = new UUID((ulong)++sessions, 0x569e_0000_0000_0000UL);
            var endpoint = new IPEndPoint(IPAddress.Loopback, 39100 + admitted.Count);
            uint code = ++circuit;
            var packet = new UseCircuitCodePacket
            {
                CircuitCode = new UseCircuitCodePacket.CircuitCodeBlock
                {
                    Code = code,
                    ID = agent,
                    SessionID = session,
                },
            };
            byte[] bytes = packet.ToBytes();
            var buffer = new UDPPacketBuffer(endpoint);
            buffer.DataLength = bytes.Length;
            Buffer.BlockCopy(bytes, 0, buffer.Data, 0, bytes.Length);
            Scene.AuthenticateHandler.AddNewCircuit(
                code, new AgentCircuitData { AgentID = agent, SessionID = session });
            Server.PacketReceived(buffer);
            ScenePresence presence = Scene.GetScenePresence(agent);
            if (presence is null)
                throw new InvalidOperationException($"the circuit created no presence for {spec.Name}");
            if (presence.ControllingClient is not LLClientView client)
                throw new InvalidOperationException($"{spec.Name} has no LLClientView");
            client.IsActive = true;
            client.m_viewerHandShakeFlags = spec.Handshake;

            // 954's left side, and 918's first test: the presence carries its own
            // environment, which the port has no field to read. Recorded here and
            // named as the divergence in docs/found/Q569e.md, not compared.
            if (spec.OwnEnvironment)
                presence.Environment = Frozen(spec.Target ?? 0.40);
            else if (spec.Target is { } target)
                Claim(spec, target);
            if (spec.Deleted)
                SetMember(presence, "IsDeleted", true);
            if (spec.InTransit)
                presence.IsInTransit = true;
            if (spec.Npc)
                SetMember(presence, "IsNPC", true);
            // The pin's constructor makes every presence a child agent
            // (ScenePresence.cs 1185, and SceneGraph.cs 733's own comment says
            // so), and ForEachRootScenePresence drops a child at 1454 before the
            // walk's body runs, so a rig that leaves the flag alone records a
            // walk over nobody. A real viewer is promoted by CompleteMovement's
            // MakeRootAgent (2325, 1435), which first waits for a departing
            // region's UpdateAgent (2341), builds a physics actor and sends the
            // region handshake; none of that is state this row's two handlers
            // read, so the raw flag is written here as the sibling oracles write
            // it (object-buy-oracle 1277, parcel-ownership-oracle 530,
            // iar-oracle 553, land-buy-oracle 1263). A child case still asks for
            // the child, and Describe records which the rig made.
            presence.IsChildAgent = spec.Child;
            presence.AbsolutePosition = new Vector3(spec.X, spec.Y, 25f);
            admitted.Add((spec.Name, agent, presence));
        }

        /// <summary>
        /// Put one viewer's frozen environment on its own cell, so 999-1003 answers
        /// it for that viewer and for that viewer alone. Two viewers standing on one
        /// cell would answer one environment between them and the second claim would
        /// silently replace the first, so a repeated cell is a failure rather than a
        /// last write wins.
        /// </summary>
        void Claim(ViewerSpec spec, double target)
        {
            if (!rig.LandObjects)
                throw new InvalidOperationException(
                    $"{spec.Name} names a day fraction of {target}, but the rig answers no "
                    + "land object: 999 would return null, 1000's test would fail and the "
                    + "viewer would be told the region's or the module's environment");
            (int X, int Y) cell = ((int)spec.X, (int)spec.Y);
            if (landEnvironments.ContainsKey(cell))
                throw new InvalidOperationException(
                    $"{spec.Name} claims cell {cell}, which an earlier viewer already holds");
            landEnvironments[cell] = Frozen(target);
        }

        /// <summary>
        /// The environment 953-957 would choose for one viewer, and which of the
        /// pin's four answers it was. The choice is reproduced here rather than
        /// asked of the walk because the rig has to know which answer a case is
        /// testing; the case's own witness is still the phase the packet carries.
        /// </summary>
        (ViewerEnvironment Environment, string Source) Choose(ScenePresence presence)
        {
            if (presence.Environment is not null)
                return (presence.Environment, "presence");
            ViewerEnvironment answered =
                Module.GetEnvironment(presence.AbsolutePosition.X, presence.AbsolutePosition.Y);
            return (answered, SourceOf(answered));
        }

        /// <summary>
        /// Which of the pin's four answers 999-1003 returned. The three land cells,
        /// the region and the module's default are each one object here, so identity
        /// settles it; anything else is an environment the rig never named, and
        /// naming it wrongly would record a case as testing an answer it did not test.
        /// </summary>
        string SourceOf(ViewerEnvironment environment)
        {
            foreach (ViewerEnvironment cell in landEnvironments.Values)
                if (ReferenceEquals(environment, cell))
                    return "land";
            if (regionEnv is not null && ReferenceEquals(environment, regionEnv))
                return "region";
            if (ReferenceEquals(environment, StaticDefault()))
                return "default";
            throw new InvalidOperationException(
                $"the lookup answered an environment the rig never named "
                + $"(DayLength {environment?.DayLength}, DayOffset {environment?.DayOffset})");
        }

        /// <summary>
        /// 999's <c>GetLandObject</c>. A cell the rig claimed answers a land object
        /// whose <c>LandData.Environment</c> is that viewer's frozen environment;
        /// any other cell answers one whose <c>LandData</c> carries no environment,
        /// so 1000's test fails and 1003 reaches the region's and then the module's.
        /// A rig with <c>LandObjects</c> off answers null, which is the other way
        /// 1000's test fails.
        ///
        /// The object is a proxy and not a <c>LandObject</c>. The pin's constructor
        /// at 339 takes no data and leaves <c>m_landData</c> null, so writing
        /// <c>land.LandData.Environment</c> on it could not work at all; and at 335
        /// the same constructor subscribes the new object to the scene's
        /// <c>OnFrame</c>, which would put a second listener on the very tick this
        /// rig measures and freeze the gate clock behind it.
        /// </summary>
        ILandObject LandAnswer(float x, float y)
        {
            if (!rig.LandObjects)
                return null;
            var data = new LandData();
            if (landEnvironments.TryGetValue(((int)x, (int)y), out ViewerEnvironment environment))
                data.Environment = environment;
            return InputProxy.For<ILandObject>((m, _) => m == "get_LandData" ? data : null);
        }

        /// <summary>What the rig admitted, for the fixture's head.</summary>
        public JsonObject Describe(string name)
        {
            var viewers = new JsonArray();
            foreach ((string viewer, UUID agent, ScenePresence presence) in admitted)
            {
                (ViewerEnvironment environment, string source) = Choose(presence);
                viewers.Add(new JsonObject
                {
                    ["name"] = viewer,
                    ["agent"] = agent.ToString(),
                    ["handshake"] = presence.ControllingClient is LLClientView client
                        ? client.m_viewerHandShakeFlags
                        : 0,
                    ["child_agent"] = presence.IsChildAgent,
                    ["deleted"] = (bool)GetMember(presence, "IsDeleted"),
                    ["in_transit"] = presence.IsInTransit,
                    ["npc"] = (bool)GetMember(presence, "IsNPC"),
                    ["position"] = Num(presence.AbsolutePosition.X, presence.AbsolutePosition.Y,
                        presence.AbsolutePosition.Z),
                    ["source"] = source,
                    ["day_length"] = environment?.DayLength ?? -1,
                    // The offset, not the length, is what places the fraction on the
                    // day: the length is the rig's frozen one for every environment it
                    // freezes, and the fraction is (clock + offset) mod length.
                    ["day_offset"] = environment?.DayOffset ?? 0,
                });
            }
            return new JsonObject
            {
                ["name"] = name,
                ["estate_override"] = Scene.RegionInfo.EstateSettings.AllowEnvironmentOverride,
                ["land_objects"] = rig.LandObjects,
                ["region_environment"] = rig.RegionEnvironment,
                ["default_preset"] = rig.PresetDefault,
                ["viewer_cache"] = Server.SupportViewerObjectsCache,
                ["clients"] = Scene.GetNumberOfClients(),
                // The list 948 iterates and whose own filter at SceneGraph.cs
                // 1454 drops a child agent and a deleted presence: the count the
                // walk starts from, and a different number from the clients 943
                // reads. A rig whose two disagree has a presence the walk cannot
                // reach, which is otherwise indistinguishable from a closed gate.
                ["presences"] = Scene.GetScenePresences().Count,
                ["viewers"] = viewers,
            };
        }

        public JsonObject Run(StepSpec step, LogRecorder logs)
        {
            if (step.EstateOverride is { } overrideValue)
                Scene.RegionInfo.EstateSettings.AllowEnvironmentOverride = overrideValue;
            double before = Framets(Module);
            if (step.FrametsDelta is { } delta)
                SetFramets(Module, Util.GetTimeStamp() - delta);

            // The fraction each viewer's environment answers, read before the step
            // so the window it came from is the one the packet was computed in.
            var fractions = new Dictionary<string, float>(StringComparer.Ordinal);
            var sources = new Dictionary<string, string>(StringComparer.Ordinal);
            foreach ((string viewer, _, ScenePresence presence) in admitted)
            {
                (ViewerEnvironment environment, string source) = Choose(presence);
                sources[viewer] = source;
                fractions[viewer] = Bracket(Module, environment);
            }

            logs.Clear();
            int refreshMark = refreshes.Count;
            int packetMark = Server.PacketsSent.Count;
            string thrown = null;
            try
            {
                if (step.SecondLoad)
                    Module.RegionLoaded(Scene);
                else if (step.Entry)
                    foreach ((_, _, ScenePresence presence) in admitted)
                        Scene.EventManager.TriggerAvatarEnteringNewParcel(presence, 0, RegionId);
                else
                    Scene.EventManager.TriggerOnFrame();
            }
            catch (Exception error)
            {
                thrown = Thrown(error);
            }

            var sent = new JsonArray();
            for (int i = packetMark; i < Server.PacketsSent.Count; i++)
            {
                if (Server.PacketsSent[i] is SimulatorViewerTimeMessagePacket packet)
                    sent.Add(Packet(packet, (int)Server.CategoriesSent[i]));
            }
            Server.PacketsSent.RemoveRange(packetMark, Server.PacketsSent.Count - packetMark);
            Server.CategoriesSent.RemoveRange(packetMark, Server.CategoriesSent.Count - packetMark);

            var refresh = new JsonArray();
            for (int i = refreshMark; i < refreshes.Count; i++)
            {
                (int interpolate, UUID agent) = refreshes[i];
                refresh.Add(new JsonObject
                {
                    ["interpolate"] = interpolate,
                    ["viewer"] = admitted.FirstOrDefault(view => view.Agent == agent).Name,
                    ["agent"] = agent.ToString(),
                });
            }

            string rows = string.Join(" | ", logText(logs));
            trace.Add($"{step.Name}: clients {Scene.GetNumberOfClients()}, "
                + $"presences {Scene.GetScenePresences().Count}, sent {sent.Count}, "
                + $"refresh {refresh.Count}, thrown {thrown ?? "none"}, logs "
                + (rows.Length == 0 ? "none" : rows));

            var perViewer = new JsonArray();
            foreach ((string viewer, _, ScenePresence presence) in admitted)
            {
                ViewerEnvironment chosen = Choose(presence).Environment;
                float after = Bracket(Module, chosen);
                float was = fractions[viewer];
                if (after != was)
                {
                    // The two readings above already agree, so a movement across the
                    // step means the step changed what this viewer answers - the land
                    // channel's answer, the presence's own environment, or the estate
                    // settings 921 reads. It is recorded with the environment's two
                    // fields and the raw double 1016 computes so the cause can be read
                    // off the message rather than guessed.
                    double raw = ((Util.UnixTimeSinceEpochSecs() + chosen.DayOffset)
                        % chosen.DayLength) / chosen.DayLength;
                    throw new InvalidOperationException(
                        $"step {step.Name}, viewer {viewer}: the day fraction moved across the "
                        + $"step from {was:R} (0x{BitConverter.SingleToInt32Bits(was):x8}) to "
                        + $"{after:R} (0x{BitConverter.SingleToInt32Bits(after):x8}); source "
                        + $"{sources[viewer]}, DayLength {chosen.DayLength}, DayOffset "
                        + $"{chosen.DayOffset}, raw double {raw:R}, clock "
                        + $"{Util.UnixTimeSinceEpochSecs():R}");
                }
                perViewer.Add(new JsonObject
                {
                    ["viewer"] = viewer,
                    ["source"] = sources[viewer],
                    ["day_fraction_before"] = was,
                    ["day_fraction_after"] = after,
                    ["frozen"] = true,
                });
            }

            return new JsonObject
            {
                ["name"] = step.Name,
                ["thrown"] = thrown,
                ["clients"] = Scene.GetNumberOfClients(),
                ["estate_override"] = Scene.RegionInfo.EstateSettings.AllowEnvironmentOverride,
                ["framets_before"] = before,
                ["framets_after"] = Framets(Module),
                // The gate's input and the step's own action, both recorded so a
                // reader of the fixture can derive which steps the gate opened
                // without matching a step's name: 934 compares `now - m_framets`
                // against 2.5, and `m_framets` was written `now - delta` above, so
                // the comparison is `delta >= 2.5` - except on a step that ran
                // `RegionLoaded`, where 205 wrote 0 and the comparison is the
                // uptime. `framets_before`/`after` cannot witness this: they straddle
                // the write at 844, so they differ on a closed gate too.
                ["framets_delta"] = step.FrametsDelta,
                ["raised"] = step.SecondLoad
                    ? "region-loaded"
                    : step.Entry
                        ? "parcel-entry"
                        : "on-frame",
                ["enabled"] = Enabled(Module),
                ["sent"] = sent,
                ["refresh"] = refresh,
                ["viewers"] = perViewer,
                ["logs"] = logs.Rows(),
            };
        }

        /// <summary>
        /// <c>GetDayFractionTime</c> twice, one call either side of the step, and
        /// the float they must agree on. Two readings of a frozen environment are
        /// the only witness this tool has that the fraction the packet carried is
        /// the fraction the case named.
        ///
        /// The agreement holds only because the rig freezes the day length at
        /// <see cref="FrozenDayLength"/>. The pin derives the fraction from the wall
        /// clock at 1015-1016, so at the pin's own 14400 s one second of frame moves
        /// it by 1/14400 - some sixty thousand f32 ulps near 0.4 - and two readings
        /// of one step never agree. At <see cref="FrozenDayLength"/> a second moves
        /// it by 5e-10, a hundredth of one ulp, so the two readings are the same
        /// float and so is the one the send used. A day length that is not the
        /// rig's is therefore checked before the two readings are, because its
        /// disagreement would otherwise read as a host too slow rather than as an
        /// environment the rig never named.
        /// </summary>
        static float Bracket(EnvironmentModule module, ViewerEnvironment environment)
        {
            if (environment is null)
                throw new InvalidOperationException("the lookup answered no environment");
            if (environment.DayLength != FrozenDayLength)
                throw new InvalidOperationException(
                    $"the lookup answered an environment the rig did not freeze: DayLength "
                    + $"{environment.DayLength}, DayOffset {environment.DayOffset}. 170's "
                    + "m_DefaultEnv ??= new ViewerEnvironment() installed the pin's own default, "
                    + "whose fraction moves at 1/14400 per second");
            float first = module.GetDayFractionTime(environment);
            float second = module.GetDayFractionTime(environment);
            if (first != second)
                throw new InvalidOperationException(
                    $"GetDayFractionTime answered {first} "
                    + $"(0x{BitConverter.SingleToInt32Bits(first):x8}) and then {second} "
                    + $"(0x{BitConverter.SingleToInt32Bits(second):x8}) for one frozen "
                    + "environment, so the frame ran longer than the drift budget allows");
            return first;
        }

        JsonObject Packet(SimulatorViewerTimeMessagePacket packet, int category)
        {
            SimulatorViewerTimeMessagePacket.TimeInfoBlock info = packet.TimeInfo;
            byte[] bytes = packet.ToBytes();
            Phases.Add(info.SunPhase);
            return new JsonObject
            {
                ["type"] = packet.Type.ToString(),
                ["length"] = packet.Length,
                ["category"] = category,
                ["reliable"] = packet.Header.Reliable,
                ["zerocoded"] = packet.Header.Zerocoded,
                ["usec_since_start"] = info.UsecSinceStart,
                ["sec_per_day"] = info.SecPerDay,
                ["sec_per_year"] = info.SecPerYear,
                ["sun_direction"] = Num(info.SunDirection.X, info.SunDirection.Y, info.SunDirection.Z),
                ["sun_phase"] = info.SunPhase,
                ["sun_phase_bits"] = BitConverter.SingleToInt32Bits(info.SunPhase),
                ["sun_ang_velocity"] = Num(info.SunAngVelocity.X, info.SunAngVelocity.Y,
                    info.SunAngVelocity.Z),
                ["bytes_hex"] = Convert.ToHexString(bytes),
            };
        }

        public void Dispose()
        {
            try
            {
                helpers.SceneManager?.Close();
            }
            catch (Exception)
            {
                // A rig that cannot close its scene manager has already failed a
                // case; the disposal must not replace that failure.
            }
        }

        static object Forward(object target, string name, object[] args)
        {
            MethodInfo real = target.GetType()
                .GetMethods(BindingFlags.Instance | BindingFlags.Public)
                .FirstOrDefault(candidate => candidate.Name == name
                    && candidate.GetParameters().Length == (args?.Length ?? 0));
            if (real is null)
                throw new InvalidOperationException(
                    $"nothing to forward {name} to on {target.GetType().Name}");
            return real.Invoke(target, args);
        }
    }

    // ------------------------------------------------------------- frozen clock

    /// <summary>
    /// An environment whose day fraction is <paramref name="target"/>, frozen by
    /// the day length this tool records rather than by an instant it cannot reach.
    /// See the head comment.
    /// </summary>
    static ViewerEnvironment Frozen(double target)
    {
        long now = (long)Util.UnixTimeSinceEpochSecs();
        long residue = (long)Math.Round(target * FrozenDayLength);
        long offset = residue - now;
        if (offset is < int.MinValue or > int.MaxValue)
            throw new InvalidOperationException(
                $"the offset for target {target} ({offset}) does not fit the pin's int DayOffset");
        return new ViewerEnvironment { DayLength = FrozenDayLength, DayOffset = (int)offset };
    }

    // ------------------------------------------------------------------ helpers

    static JsonArray Num(params float[] values)
    {
        var array = new JsonArray();
        foreach (float value in values)
            array.Add(value);
        return array;
    }

    static string Thrown(Exception error) => error.GetType().FullName + ": " + error.Message;

    static InvalidOperationException Unexpected(string type, string method) =>
        new($"unexpected {type}.{method}");

    static IEnumerable<string> logText(LogRecorder logs) =>
        logs.Rows().Select(row => row!.ToJsonString());

    /// <summary>
    /// A stable, readable id per viewer name, so the fixture's own words and the
    /// recorded agent ids line up without a lookup table.
    /// </summary>
    static UUID AgentId(string name)
    {
        ulong hash = 1469598103934665603UL;
        foreach (char c in name)
        {
            hash ^= (byte)c;
            hash *= 1099511628211UL;
        }
        // The lane's marker in the first word and the hash in the last twelve
        // digits, so a recorded id reads as this row's without a lookup table.
        // The string form is the one the region id above uses; a `ulong` pair
        // would have to say which half is which, and the fixture only ever
        // carries the text.
        return new UUID($"569e0000-0000-4000-8000-{hash & 0xffff_ffff_ffffUL:x12}");
    }

    static bool Enabled(EnvironmentModule module) => (bool)GetMember(module, "Enabled");

    static double Framets(EnvironmentModule module) => (double)GetMember(module, "m_framets");

    static void SetFramets(EnvironmentModule module, double value) =>
        SetMember(module, "m_framets", value);

    /// <summary>
    /// Reads a member that is public, private or protected-internal on the pin's
    /// side: the property's accessor when there is one, its compiler-generated
    /// backing field when the accessor is not, and the field otherwise.
    /// <c>ScenePresence.IsDeleted</c> (<c>EntityBase.cs</c> 90,
    /// <c>protected internal set</c>) and <c>IsNPC</c> (118, <c>private set</c>)
    /// both need it, as do the module's private <c>Enabled</c> (54) and
    /// <c>m_framets</c> (73).
    /// </summary>
    static object GetMember(object target, string name)
    {
        PropertyInfo property = target.GetType().GetProperty(
            name, BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance);
        if (property?.GetGetMethod(true) is { } get)
            return get.Invoke(target, null);
        if (BackingField(target, name) is { } field)
            return field.GetValue(target);
        throw new InvalidOperationException($"{target.GetType().Name}.{name} is missing");
    }

    static void SetMember(object target, string name, object value)
    {
        PropertyInfo property = target.GetType().GetProperty(
            name, BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance);
        if (property?.GetSetMethod(true) is { } set)
        {
            set.Invoke(target, new[] { value });
            return;
        }
        if (BackingField(target, name) is { } field)
        {
            field.SetValue(target, value);
            return;
        }
        throw new InvalidOperationException($"{target.GetType().Name}.{name} is missing");
    }

    static FieldInfo BackingField(object target, string name) =>
        target.GetType().GetField(
            $"<{name}>k__BackingField",
            BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public)
        ?? target.GetType().GetField(
            name, BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public);

    // ------------------------------------------------------------------ verify

    /// <summary>
    /// The clock windows move between runs, so the fields that carry one are
    /// dropped and everything else is compared exactly. The gate's own readings
    /// (<c>framets_before</c>, <c>framets_after</c>) come off the monotonic clock
    /// at <c>Util.cs</c> 3678-3681 and are not reproducible; the packet's first
    /// field and the bytes that carry it are not either. The <c>wire</c> section
    /// keeps its bytes: it pins that field to zero, so what it records repeats.
    ///
    /// <c>day_offset</c> goes for the same reason and a different one: the rig
    /// solves it against the wall clock so 1016's quotient lands on the target
    /// fraction, so it moves with the second the rig ran in. The fraction beside
    /// it is the witness and it does not - a frozen day length makes
    /// <c>(clock + offset) mod length / length</c> the target to within 5e-10 a
    /// second, which is what <c>Bracket</c> checks twice around every step. The
    /// agent ids stay: <see cref="AgentId"/> hashes the viewer's name, so they
    /// repeat. <c>framets_delta</c> and <c>raised</c> stay for the same reason -
    /// both are the rig's own instruction to the step and not a reading off a
    /// clock - and they are the two fields a reader needs to derive which steps
    /// the gate opened.
    /// </summary>
    static JsonObject Project(JsonNode rig)
    {
        JsonObject clone = (JsonObject)rig.DeepClone();
        foreach (JsonObject viewer in (JsonArray)clone["viewers"])
            viewer.Remove("day_offset");
        foreach (JsonObject step in (JsonArray)clone["steps"])
        {
            step.Remove("framets_before");
            step.Remove("framets_after");
            foreach (JsonObject packet in (JsonArray)step["sent"])
            {
                packet.Remove("usec_since_start");
                packet.Remove("bytes_hex");
            }
        }
        return clone;
    }

    static string Verify(string storedJson, JsonObject observed)
    {
        JsonNode stored = JsonNode.Parse(storedJson);
        JsonArray oldRigs = (JsonArray)stored["rigs"];
        JsonArray newRigs = (JsonArray)observed["rigs"];
        if (oldRigs.Count != newRigs.Count)
            return $"rig count {oldRigs.Count} vs {newRigs.Count}";
        for (int i = 0; i < oldRigs.Count; i++)
        {
            string name = oldRigs[i]["name"]?.GetValue<string>();
            int oldCount = Count(oldRigs[i]);
            int newCount = Count(newRigs[i]);
            if (oldCount != newCount)
                return $"rig {name}: packet count {oldCount} vs {newCount}";
            string difference = Difference(Project(newRigs[i]), Project(oldRigs[i]), $"rig {name}");
            if (difference is not null)
                return difference;
        }
        return null;
    }

    static int Count(JsonNode rig) =>
        ((JsonArray)rig["steps"]).Sum(step => ((JsonArray)step["sent"]).Count);

    static string Difference(JsonNode observed, JsonNode stored, string path)
    {
        if (observed is JsonObject observedObject && stored is JsonObject storedObject)
        {
            foreach (var field in observedObject)
            {
                string key = $"{path}.{field.Key}";
                if (!storedObject.TryGetPropertyValue(field.Key, out var value))
                    return $"{key} (missing)";
                if (Difference(field.Value, value, key) is { } difference)
                    return difference;
            }
            foreach (var field in storedObject)
                if (!observedObject.ContainsKey(field.Key))
                    return $"{path}.{field.Key} (extra)";
            return null;
        }
        return JsonNode.DeepEquals(observed, stored) ? null : path;
    }

    // ------------------------------------------------------------------- proxies

    /// <summary>
    /// A dispatch proxy answering one interface by member name. The land channel
    /// is wrapped rather than replaced - its handler forwards everything it does
    /// not answer to the rig's own <see cref="TestLandChannel"/> by reflection -
    /// so the rest of the scene still reaches the real channel.
    /// </summary>
    public class InputProxy : DispatchProxy
    {
        Func<string, object[], object> read;

        public static T For<T>(Func<string, object[], object> read) where T : class
        {
            T proxy = Create<T, InputProxy>();
            ((InputProxy)(object)proxy).read = read;
            return proxy;
        }

        protected override object Invoke(MethodInfo method, object[] args) => read(method.Name, args);
    }

    /// <summary>
    /// The log recorder: the same factory swap the environment-module oracle uses,
    /// keeping the level and the logger category beside every message so the
    /// fixture can say which category a line arrived under and can tell an
    /// event-manager dispatch failure - which the trigger swallows - from a gate
    /// that simply stayed shut.
    /// </summary>
    sealed class LogRecorder : ILoggerFactory
    {
        readonly List<(string Category, LogLevel Level, string Message)> entries = new();

        public void Clear()
        {
            lock (entries)
                entries.Clear();
        }

        public JsonArray Rows()
        {
            var rows = new JsonArray();
            lock (entries)
            {
                foreach ((string category, LogLevel level, string message) in entries)
                {
                    rows.Add(new JsonObject
                    {
                        ["category"] = category,
                        ["level"] = level.ToString(),
                        ["message"] = message,
                    });
                }
            }
            return rows;
        }

        public ILogger CreateLogger(string categoryName) => new Recorder(this, categoryName);
        public void AddProvider(ILoggerProvider provider) { }
        public void Dispose() { }

        sealed class Recorder : ILogger
        {
            readonly LogRecorder owner;
            readonly string category;

            public Recorder(LogRecorder owner, string category)
            {
                this.owner = owner;
                this.category = category;
            }

            public IDisposable BeginScope<TState>(TState state) where TState : notnull => NullScope.Instance;
            public bool IsEnabled(LogLevel logLevel) => true;

            public void Log<TState>(LogLevel logLevel, EventId eventId, TState state, Exception exception,
                Func<TState, Exception, string> formatter)
            {
                lock (owner.entries)
                    owner.entries.Add((category, logLevel, formatter(state, exception)));
            }
        }

        sealed class NullScope : IDisposable
        {
            public static readonly NullScope Instance = new();
            public void Dispose() { }
        }
    }
}