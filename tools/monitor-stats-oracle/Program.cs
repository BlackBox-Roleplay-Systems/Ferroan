// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The pinned MonitorModule's figures, for P5.79 (Q700).
//
// It runs the pin's own `MonitorModule` against a short `Scene` and a short
// `SimStatsReporter`, the same pair `tools/script-stats-oracle` drives, and
// records:
//
//   * every static monitor `AddMonitors` builds, with `GetName`, `GetValue`,
//     `GetValue().ToString()`, `GetFriendlyName` and `GetFriendlyValue`
//     (`MonitorModule.cs` 138-311 and 313-328 at Pin10 `7dbaf74dd6`);
//   * every Stat `RegisterStatsManagerRegionStatistics` registers, with its
//     short name, unit and pulled value (404-426), plus the `SlowFrames` stat
//     the reporter registers (`SimStatsReporter.cs` 202-214);
//   * `GetExtraSimStats`, which `StatsPage` and `DebugMonitors` print after
//     the monitors;
//   * the registration-order capture: the array the pin's closures hold when
//     `AddRegion` runs, before the first report replaces it
//     (`SimStatsReporter.cs` 123 and 400).
//
// The four monitors that read the .NET runtime rather than the scene
// (`GCMemoryMonitor`, `PWSMemoryMonitor`, `ThreadCountMonitor`,
// `LastFrameTimeMonitor`) are recorded under `volatile_monitors`: their values
// move between runs, so no fixture can compare them. Their `GetFriendlyName`
// and the literal suffix `GetFriendlyValue` appends to the value do not move,
// and are recorded under `volatile_friendly` so that all thirty-one friendly
// names are checked against the pin by a test the tree ships.
//
// Usage: MonitorStatsOracle cases.json figures.json

using System.Collections;
using System.Diagnostics;
using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Framework.Monitoring;
using OpenSim.Region.CoreModules.Framework.Monitoring;
using OpenSim.Region.Framework.Scenes;
using RegionInfo = OpenSim.Framework.RegionInfo;

if (args.Length != 2)
{
    Console.Error.WriteLine("usage: MonitorStatsOracle cases.json figures.json");
    return 1;
}

var description = System.Runtime.InteropServices.RuntimeInformation.FrameworkDescription;
if (!description.Contains("10.0.14", StringComparison.Ordinal))
{
    Console.Error.WriteLine("runtime " + description);
    return 1;
}

if (CultureInfo.CurrentCulture.Name != "en-US")
{
    Console.Error.WriteLine("culture " + CultureInfo.CurrentCulture.Name);
    return 1;
}

if (!BitConverter.IsLittleEndian)
{
    Console.Error.WriteLine("little-endian");
    return 1;
}

// One root for the build and the check, as the script-stats oracle's: the
// project binds the root it compiled against into the assembly as metadata,
// and the pin is the one docs/REFERENCES.md records for the
// `OpenSim-Tranquillity` row, which is the revision P5.79 cites.
string builtRoot = Assembly.GetEntryAssembly()?
    .GetCustomAttributes<AssemblyMetadataAttribute>()
    .FirstOrDefault(attribute => attribute.Key == "FerroanRef")?.Value;
if (string.IsNullOrEmpty(builtRoot))
{
    Console.Error.WriteLine("monitor-stats: the assembly carries no FerroanRef metadata; build it from the project, not a copied output");
    return 1;
}
if (!Path.IsPathFullyQualified(builtRoot))
{
    Console.Error.WriteLine("monitor-stats: the reference root " + builtRoot + " is not an absolute path");
    return 1;
}
string envRoot = Environment.GetEnvironmentVariable("FERROAN_REF");
if (!string.IsNullOrEmpty(envRoot) && !Path.GetFullPath(envRoot).Equals(Path.GetFullPath(builtRoot), StringComparison.Ordinal))
{
    Console.Error.WriteLine("monitor-stats: built from " + builtRoot + " but FERROAN_REF names " + envRoot);
    return 1;
}
string wantPin = ReferencePins.Revision("OpenSim-Tranquillity");
string checkout = Path.Combine(builtRoot, "OpenSim-Tranquillity");
if (Git(checkout, "rev-parse", "HEAD") != wantPin)
{
    Console.Error.WriteLine("pin mismatch: built against " + checkout + " at " + Git(checkout, "rev-parse", "HEAD") + ", REFERENCES.md records " + wantPin);
    return 1;
}
if (Git(checkout, "status", "--porcelain").Length != 0)
{
    Console.Error.WriteLine("checkout is dirty");
    return 1;
}

JsonDocument document;
try
{
    document = JsonDocument.Parse(File.ReadAllText(args[0]));
}
catch (Exception ex)
{
    Console.Error.WriteLine(ex.Message);
    return 1;
}

if (document.RootElement.ValueKind != JsonValueKind.Array || document.RootElement.GetArrayLength() == 0)
{
    Console.Error.WriteLine("no cases");
    return 1;
}

long frequency = Stopwatch.Frequency;

// The four monitors that read the process rather than the scene:
// `GC.GetTotalMemory(false)`, `Process.PrivateMemorySize64`,
// `Process.Threads.Count` and `Environment.TickCount - MonitorLastFrameTick`.
// Their values move between runs, so they are named here and left out of the
// recording. `fixtures/status/monitor.xml`, captured from a running region at
// the P0.12 pin, shows what one of them reports. Ferroan publishes 0 for each,
// the constant P0.12 emitted, which is what the row asks a name the scene
// cannot count to keep.
string[] volatileMonitors =
{
    "GCMemoryMonitor",
    "PWSMemoryMonitor",
    "ThreadCountMonitor",
    "LastFrameTimeMonitor",
};

var cases = new List<object>();
var canonical = new StringBuilder();
// The four volatile monitors' static parts, read from the first case's module:
// `GetFriendlyName` and the suffix `GetFriendlyValue` appends are literals in the
// pin's classes, so they do not move between runs even though the value does.
List<VolatileFriendly> volatileFriendly = null;

foreach (var item in document.RootElement.EnumerateArray())
{
    if (!item.TryGetProperty("name", out var nameProp) || nameProp.ValueKind != JsonValueKind.String)
    {
        Console.Error.WriteLine("name");
        return 1;
    }
    var name = nameProp.GetString();
    if (!TryInt(item, "active", out var active) || !TryInt(item, "events", out var events))
    {
        Console.Error.WriteLine(name + " count");
        return 1;
    }
    // `AddFrameStats`'s first two arguments are the frame's time dilation and
    // its physics contribution (`SimStatsReporter.cs` 459-461). Ferroan's
    // reporter adds 1.0 of physics per frame and the frame's stored dilation,
    // so a case names the dilation and the physics contribution stays 1.
    float dilation = TryBits(item, "dilation_bits", out var dilationBits) ? dilationBits : 1.0f;
    // The frame's other contributions. `AddFrameStats` takes each one and
    // `statsHeartBeat` scales the sums by `perframefactor` into their slots
    // (`SimStatsReporter.cs` 344-352, 376-390), so a case that names them
    // gives every frame-time slot a value of its own and a mapping that reads
    // the wrong slot cannot match the recording. The physics contribution
    // stays below the frame count so `PhysicsFPS` differs from `SimFPS`
    // rather than being clamped to it (`SimStatsReporter.cs` 331-334).
    float physicsFps = TryBits(item, "physics_fps_bits", out var physicsBits) ? physicsBits : 1.0f;
    int agentMs = TryInt(item, "agent_ms", out var agentMilliseconds) ? agentMilliseconds : 0;
    int physicsMs = TryInt(item, "physics_ms", out var physicsMilliseconds) ? physicsMilliseconds : 0;
    int otherMs = TryInt(item, "other_ms", out var otherMilliseconds) ? otherMilliseconds : 0;
    int sleepMs = TryInt(item, "sleep_ms", out var sleepMilliseconds) ? sleepMilliseconds : 0;
    int frameMsInput = TryInt(item, "frame_ms_input", out var frameMilliseconds) ? frameMilliseconds : 0;
    if (!TryBits(item, "update_bits", out var update))
    {
        Console.Error.WriteLine(name + " bits");
        return 1;
    }
    if (update <= 0)
    {
        Console.Error.WriteLine(name + " update");
        return 1;
    }
    // An absent or empty `frames` array is the idle case: no frame, so no
    // frame sums and no script milliseconds.
    var frames = item.TryGetProperty("frames", out var found) && found.ValueKind == JsonValueKind.Array
        ? found
        : throw new InvalidOperationException(name + " frames");

    // The scene graph's counts, which `RegisterStatsManagerRegionStatistics`
    // and the scene monitors read at request time (SceneGraph.cs 857-902).
    int rootAgents = TryInt(item, "root_agents", out var roots) ? roots : 0;
    int childAgents = TryInt(item, "child_agents", out var children) ? children : 0;
    int npcs = TryInt(item, "npcs", out var npcCount) ? npcCount : 0;
    int physicalPrims = TryInt(item, "physical_prims", out var physical) ? physical : 0;
    int totalObjects = TryInt(item, "total_objects", out var parts) ? parts : 0;
    int unackedBytes = TryInt(item, "unacked_bytes", out var unacked) ? unacked : 0;
    int agentUpdates = TryInt(item, "agent_updates", out var updates) ? updates : 0;

    var frameInputs = new List<(long Ticks, long Frequency)>();
    foreach (var frame in frames.EnumerateArray())
    {
        if (!TryLong(frame, "ticks", out var ticks) || !TryLong(frame, "frequency", out var frameFrequency) || frameFrequency <= 0)
        {
            Console.Error.WriteLine(name + " frame");
            return 1;
        }
        if (frameFrequency != frequency)
        {
            Console.Error.WriteLine(name + " frequency " + frameFrequency.ToString(CultureInfo.InvariantCulture) + " runtime " + frequency.ToString(CultureInfo.InvariantCulture));
            return 1;
        }
        frameInputs.Add((ticks, frameFrequency));
    }

    var scene = new Scene(new RegionInfo());
    SetField(scene, "m_active", true);
    var reporter = new SimStatsReporter(scene);
    // The timer fires on a thread pool thread; this oracle drives the heartbeat
    // itself, so the automatic one is closed as the script-stats oracle closes
    // it. A background report would move the array between two reads.
    reporter.Close();
    // `Scene.StatsReporter` is assigned at Scene.cs 1213, inside the initialisation
    // a short scene never runs, and `RegisterStatsManagerRegionStatistics` reads
    // `m_scene.StatsReporter.LastReportedSimStats` (MonitorModule.cs 413). The
    // property has a private setter, so the reporter this oracle drives is
    // installed the way `Scene.Initialise` would install it.
    AttachReporter(scene, reporter);
    SetField(scene.SceneGraph, "m_activeScripts", active);
    SetField(scene.SceneGraph, "m_numRootAgents", rootAgents);
    SetField(scene.SceneGraph, "m_numChildAgents", childAgents);
    SetField(scene.SceneGraph, "m_numRootNPC", npcs);
    SetField(scene.SceneGraph, "m_physicalPrim", physicalPrims);
    SetPartCount(scene.SceneGraph, totalObjects);

    // The reporter reads the live stopwatch. Land updateElapsed on the exact
    // float bin the case names so the reported FPS and the agent update rate
    // stay fixed; the attempt count is bounded, as in the script-stats oracle.
    float updateSeconds = 1.0f / update;
    double overheadMs = 0.05;
    const int MaxAttempts = 4000;
    float[] values = null;
    for (int attempt = 0; attempt < MaxAttempts; attempt++)
    {
        // The frame sums reset on every report, so each attempt feeds them
        // again; the scene graph's counts do not reset and stay as set.
        // `SlowFramesStat` is the one counter that does not reset
        // (`AddFrameStats` increments it per frame, `SimStatsReporter.cs`
        // 475-476), so the attempts would accumulate into it. It is zeroed at
        // the top of every attempt, which leaves the accepted attempt's own
        // frames as its value and the recording reproducible.
        reporter.SlowFramesStat.Value = 0;
        SetField(reporter, "m_scriptEventsPerSecond", 0);
        reporter.addScriptEvents(events);
        reporter.AddPacketsStats(0, 0, unackedBytes);
        if (agentUpdates != 0)
            reporter.AddAgentUpdates(agentUpdates);
        foreach (var frame in frameInputs)
        {
            SetField(scene, "m_scriptExecutionTime", frame.Ticks);
            long frameMs = scene.GetAndResetScriptExecutionTime();
            reporter.AddFrameStats(dilation, physicsFps, agentMs, physicsMs, otherMs, sleepMs, frameMsInput, frameMs);
        }
        SetField(reporter, "m_prevFrameStatsTS", 0.0d);
        SetField(reporter, "m_FrameStatsTS", 1000.0d);
        double now = Util.GetTimeStampMS();
        double centerMs = FloatBinCenterSeconds(updateSeconds) * 1000.0;
        double timeTmp = now + overheadMs - centerMs;
        SetField(reporter, "m_lastUpdateTS", timeTmp);
        InvokeHeartbeat(reporter);
        double after = (double)GetField(reporter, "m_lastUpdateTS");
        overheadMs = after - now;
        float actualUpdate = (float)((after - timeTmp) / 1000.0);
        if (!FloatBitsEqual(actualUpdate, updateSeconds))
            continue;
        values = (float[])GetField(reporter, "lastReportedSimStats");
        break;
    }
    if (values == null)
    {
        Console.Error.WriteLine(name + " heartbeat");
        return 1;
    }

    // The module is registered after the report, so its closures read the
    // array this case just wrote. The pin registers in `AddRegion`, before its
    // first report; `registration_order` below records what that costs.
    var module = NewModule(scene);
    if (volatileFriendly == null)
        volatileFriendly = ReadVolatileFriendly(module, volatileMonitors);
    List<MonitorFigure> monitors = ReadMonitors(module, volatileMonitors);
    var managed = ReadStats(module, reporter);
    var extra = reporter.GetExtraSimStats();

    canonical.Append(name)
        .Append(" array=")
        .Append(string.Join(",", Slots(values).Take((int)StatsIndex.ViewerArraySize)))
        .Append(" counts=")
        .Append(rootAgents.ToString(CultureInfo.InvariantCulture)).Append(",")
        .Append(childAgents.ToString(CultureInfo.InvariantCulture)).Append(",")
        .Append(npcs.ToString(CultureInfo.InvariantCulture)).Append(",")
        .Append(totalObjects.ToString(CultureInfo.InvariantCulture)).Append(",")
        .Append(physicalPrims.ToString(CultureInfo.InvariantCulture))
        .Append(" monitors=")
        .Append(string.Join(",", monitors.Select(monitor =>
            monitor.name + ":" + monitor.value_bits + ":" + monitor.friendly_value)))
        .Append(" managed=")
        .Append(string.Join(",", managed.Select(stat => stat.name + ":" + stat.value_bits + ":" + stat.unit)))
        .Append(" extra=")
        .Append(string.Join(",", extra.Select(pair => pair.Key + ":" + pair.Value.ToString("R", CultureInfo.InvariantCulture))))
        .Append('\n');

    cases.Add(new
    {
        name,
        // The array the monitors and the managed stats read, as hex float
        // bits. Ferroan's comparison test fills its snapshot from this and
        // from `counts`, so the mapping under test is the only thing it
        // supplies: the values and the expected text are the pin's.
        array = Slots(values).Take((int)StatsIndex.ViewerArraySize).ToList(),
        counts = new
        {
            root_agents = rootAgents,
            child_agents = childAgents,
            npcs,
            total_prims = totalObjects,
            active_prims = physicalPrims,
        },
        monitors,
        managed,
        extra = extra.ToDictionary(pair => pair.Key, pair => pair.Value.ToString("R", CultureInfo.InvariantCulture)),
    });
}

// The registration-order capture. `MonitorModule.AddRegion` calls
// `RegisterStatsManagerRegionStatistics` (102), whose closures capture
// `m_scene.StatsReporter.LastReportedSimStats` once (413). The reporter's field
// starts at a 41-slot zero array (123) and `statsHeartBeat` replaces it with a
// new array every three seconds (400), so the capture never sees a report.
// This records the capture, then replaces the field the way a heartbeat does
// and reads the same stats again.
var staleScene = new Scene(new RegionInfo());
SetField(staleScene, "m_active", true);
var staleReporter = new SimStatsReporter(staleScene);
staleReporter.Close();
AttachReporter(staleScene, staleReporter);
SetField(staleScene.SceneGraph, "m_numRootAgents", 1);
SetField(staleScene.SceneGraph, "m_numChildAgents", 2);
SetPartCount(staleScene.SceneGraph, 3);
var staleModule = NewModule(staleScene);
object captured = GetField(staleReporter, "lastReportedSimStats");
var capturedSlots = Slots((float[])captured);
var servedBefore = ReadStats(staleModule, staleReporter);
// A heartbeat assigns a new array; the captured one is untouched by it.
var replacement = new float[(int)StatsIndex.ArraySize];
replacement[(int)StatsIndex.TimeDilation] = 0.75f;
replacement[(int)StatsIndex.SimFPS] = 45f;
replacement[(int)StatsIndex.ActivePrim] = 12f;
SetField(staleReporter, "lastReportedSimStats", replacement);
var servedAfter = ReadStats(staleModule, staleReporter);
var liveSlots = Slots((float[])GetField(staleReporter, "lastReportedSimStats"));

// The runtime's own formats, which the pinned monitors call through
// `ToString("0.#")`, `ToString("0.")` and `string.Format("{0:0.###} ms", ...)`.
// Recorded here so the two whole-unit forms, which differ, are pinned on the
// runtime the pin runs on rather than guessed.
var formats = new List<object>();
foreach (double probe in new[] { 0.0, 0.75, 1.25, 2.45, 2.5, 12.0, 12.7, -3.7, 45.0, 1.0 / 3.0, 0.3333333333333333, 1234.5678 })
{
    formats.Add(new
    {
        value = probe.ToString("R", CultureInfo.InvariantCulture),
        tenth = probe.ToString("0.#", CultureInfo.InvariantCulture),
        whole = probe.ToString("0.", CultureInfo.InvariantCulture),
        millis = string.Format(CultureInfo.InvariantCulture, "{0:0.###} ms", probe),
        general = probe.ToString(CultureInfo.InvariantCulture),
        per_second = string.Format(CultureInfo.InvariantCulture, "{0} per second", probe),
        truncated = ((int)probe).ToString(CultureInfo.InvariantCulture),
    });
}

// The pin's own slot indices, reflected from the compiled enum (`SimStats.cs`
// 104-161). The four cases above cannot pin a `VIEWER_SLOT_*` constant on their
// own: seven of the slots hold 0 in every case, so a constant pointing at the
// wrong one still reads 0 and every figure still matches. This table does, and
// it covers the one slot no recording of a scene can ever make nonzero, because
// the pin never fills it (`m_pendingUploads`, `SimStatsReporter.cs` 150,
// "FIXME: Not currently filled in"). The names drive the reflection and not the
// values, because two members share 41: `ViewerArraySize` and
// `internalLSLScriptLinesPerSecond`. It sits outside `canonical`, as
// `registration_order` and `formats` do, so the digest is unchanged.
var statsIndex = new SortedDictionary<string, int>();
foreach (string statsName in Enum.GetNames(typeof(StatsIndex)))
{
    statsIndex[statsName] = (int)Enum.Parse(typeof(StatsIndex), statsName);
}
if (statsIndex["ViewerArraySize"] != 41 || statsIndex["ArraySize"] != 48)
{
    Console.Error.WriteLine("StatsIndex markers moved: " + statsIndex["ViewerArraySize"]
        + " and " + statsIndex["ArraySize"]);
    return 1;
}
foreach (var pair in statsIndex)
{
    if (pair.Value < 0 || pair.Value > 48)
    {
        Console.Error.WriteLine(pair.Key + " is " + pair.Value);
        return 1;
    }
}

// The four must be the four `AddMonitors` built, and each must carry a literal
// suffix: an empty one would mean `GetFriendlyValue` stopped being
// `<number><literal>`, and the recording would silently lose the format.
if (volatileFriendly == null || volatileFriendly.Count != volatileMonitors.Length)
{
    Console.Error.WriteLine("volatile monitors: "
        + (volatileFriendly == null ? "none read" : volatileFriendly.Count.ToString()
            + " of " + volatileMonitors.Length));
    return 1;
}
foreach (var held in volatileFriendly)
{
    if (held.format.Length == 0)
    {
        Console.Error.WriteLine(held.name + " has no literal format suffix");
        return 1;
    }
}

var digest = Convert.ToHexString(System.Security.Cryptography.SHA256.HashData(Encoding.UTF8.GetBytes(canonical.ToString()))).ToLowerInvariant();
var options = new JsonSerializerOptions { WriteIndented = true };
File.WriteAllText(args[1], JsonSerializer.Serialize(new
{
    runtime = "10.0.14",
    pin = wantPin,
    case_count = document.RootElement.GetArrayLength(),
    cases,
    digest,
    volatile_monitors = volatileMonitors,
    registration_order = new
    {
        // The array the pin's closures captured at registration.
        captured_slots = capturedSlots,
        // The array a heartbeat assigns in its place.
        live_slots = liveSlots,
        served_before = servedBefore,
        served_after = servedAfter,
    },
    formats,
    stats_index = statsIndex,
    volatile_friendly = volatileFriendly,
}, options) + "\n");
Console.WriteLine(document.RootElement.GetArrayLength().ToString(CultureInfo.InvariantCulture) + " cases " + digest);
return 0;

/// A module wired to the scene the way `AddRegion` wires it, minus the HTTP
/// handlers and the console command, which need `MainServer.Instance`.
/// Installs the reporter on the scene's private-set `StatsReporter` property.
static void AttachReporter(Scene scene, SimStatsReporter reporter)
{
    PropertyInfo property = typeof(Scene).GetProperty("StatsReporter")
        ?? throw new InvalidOperationException("StatsReporter was not found");
    MethodInfo setter = property.GetSetMethod(true)
        ?? throw new InvalidOperationException("the StatsReporter setter is missing");
    setter.Invoke(scene, new object[] { reporter });
}

static MonitorModule NewModule(Scene scene)
{
    var module = new MonitorModule();
    SetField(module, "m_scene", scene);
    module.AddMonitors();
    MethodInfo register = typeof(MonitorModule).GetMethod(
        "RegisterStatsManagerRegionStatistics",
        BindingFlags.Instance | BindingFlags.NonPublic)
        ?? throw new InvalidOperationException("RegisterStatsManagerRegionStatistics was not found");
    try
    {
        register.Invoke(module, null);
    }
    catch (TargetInvocationException exception)
    {
        throw exception.InnerException ?? exception;
    }
    return module;
}

static List<MonitorFigure> ReadMonitors(MonitorModule module, string[] volatileMonitors)
{
    // `IMonitor` is internal to the pin's module, so the list is read as objects.
    var list = (IList)GetField(module, "m_staticMonitors");
    var read = new List<MonitorFigure>();
    foreach (object monitor in list)
    {
        Type type = monitor.GetType();
        string name = (string)Call(type, monitor, "GetName");
        if (Array.IndexOf(volatileMonitors, name) >= 0)
            continue;
        read.Add(new MonitorFigure
        {
            name = name,
            friendly_name = (string)Call(type, monitor, "GetFriendlyName"),
            value_bits = Bits((double)Call(type, monitor, "GetValue")),
            // `StatsPage` writes `monitor.GetValue().ToString()`.
            text = ((double)Call(type, monitor, "GetValue")).ToString(CultureInfo.InvariantCulture),
            friendly_value = (string)Call(type, monitor, "GetFriendlyValue"),
        });
    }
    return read;
}

/// The four monitors whose values move between runs, with the two parts of them
/// that do not: `GetFriendlyName` is a string literal in each class, and
/// `GetFriendlyValue` is the value's text followed by a literal suffix —
/// `(int)(GetValue() / (1024*1024)) + "MB (Global)"` at `GCMemoryMonitor.cs` 51,
/// `(int)GetValue() + " Thread(s) (Global)"` at `ThreadCountMonitor.cs` 52. The
/// value is not recorded, because recording it would make the fixture differ
/// between two runs; the suffix is, and it is what `monitor report` prints after
/// the constant Ferroan publishes for a name the scene cannot count.
///
/// Without this the four rest on a crosscheck script under `.scratch/`, which the
/// tree does not ship, so no reader could reproduce the check that certifies them.
static List<VolatileFriendly> ReadVolatileFriendly(MonitorModule module, string[] volatileMonitors)
{
    // `IMonitor` is internal to the pin's module, so the list is read as objects.
    var list = (IList)GetField(module, "m_staticMonitors");
    var read = new List<VolatileFriendly>();
    foreach (object monitor in list)
    {
        Type type = monitor.GetType();
        string name = (string)Call(type, monitor, "GetName");
        if (Array.IndexOf(volatileMonitors, name) < 0)
            continue;
        string friendly = (string)Call(type, monitor, "GetFriendlyValue");
        int cut = 0;
        while (cut < friendly.Length
            && (char.IsDigit(friendly[cut]) || friendly[cut] == '-' || friendly[cut] == '+'
                || friendly[cut] == '.'))
        {
            cut++;
        }
        read.Add(new VolatileFriendly
        {
            name = name,
            friendly_name = (string)Call(type, monitor, "GetFriendlyName"),
            format = friendly.Substring(cut),
        });
    }
    return read;
}

static List<ManagedFigure> ReadStats(MonitorModule module, SimStatsReporter reporter)
{
    var list = (IList)GetField(module, "registeredStats");
    var read = new List<ManagedFigure>();
    foreach (Stat stat in list)
        read.Add(StatRow(stat.ShortName, stat.UnitName, stat.Value));
    // `SlowFrames` is the reporter's own stat, not the module's
    // (`SimStatsReporter.cs` 202-214), and `HandleStatsRequest` serves it in
    // the same `scene` container.
    read.Add(StatRow(reporter.SlowFramesStat.ShortName, reporter.SlowFramesStat.UnitName, reporter.SlowFramesStat.Value));
    return read;
}

static ManagedFigure StatRow(string name, string unit, double value) => new()
{
    name = name,
    unit = unit,
    value_bits = Bits(value),
    text = value.ToString("R", CultureInfo.InvariantCulture),
};


static object Call(Type type, object target, string name)
{
    MethodInfo method = type.GetMethod(name, BindingFlags.Public | BindingFlags.Instance)
        ?? throw new InvalidOperationException(name + " was not found on " + type.Name);
    try
    {
        return method.Invoke(target, null);
    }
    catch (TargetInvocationException exception)
    {
        throw exception.InnerException ?? exception;
    }
}

/// The IEEE-754 bit pattern as hex, which is the convention `Slots` uses for
/// the array. `BitConverter.GetBytes` would record the host's byte order
/// instead, and a recording that changes with the machine it was made on is
/// not a recording.
static string Bits(double value) =>
    BitConverter.DoubleToInt64Bits(value).ToString("x16", CultureInfo.InvariantCulture);

static List<string> Slots(float[] values)
{
    var slots = new List<string>();
    foreach (float value in values)
        slots.Add(BitConverter.SingleToUInt32Bits(value).ToString("x8", CultureInfo.InvariantCulture));
    return slots;
}

/// `GetTotalObjectsCount` returns `m_scenePartsByID.Count` (SceneGraph.cs
/// 875-878), so the count is set by replacing the dictionary. The heartbeat
/// reads the count and never walks the parts.
static void SetPartCount(SceneGraph graph, int count)
{
    FieldInfo field = Field(graph.GetType(), "m_scenePartsByID");
    Type type = field.FieldType;
    var dictionary = Activator.CreateInstance(type)
        ?? throw new InvalidOperationException("the part dictionary was not created");
    if (count > 0)
    {
        MethodInfo add = type.GetMethod("Add")
            ?? throw new InvalidOperationException("Add was not found");
        Type key = type.GetGenericArguments()[0];
        for (int index = 0; index < count; index++)
        {
            object id = Activator.CreateInstance(key, new object[] { (ulong)index, 0UL })
                ?? throw new InvalidOperationException("the key was not created");
            add.Invoke(dictionary, new object[] { id, null });
        }
    }
    int actual = (int)type.GetProperty("Count").GetValue(dictionary);
    if (actual != count)
        throw new InvalidOperationException("part count " + actual.ToString(CultureInfo.InvariantCulture) + " expected " + count.ToString(CultureInfo.InvariantCulture));
    field.SetValue(graph, dictionary);
}

static void InvokeHeartbeat(SimStatsReporter reporter)
{
    MethodInfo method = typeof(SimStatsReporter).GetMethod("statsHeartBeat", BindingFlags.Instance | BindingFlags.NonPublic)
        ?? throw new InvalidOperationException("statsHeartBeat was not found");
    try
    {
        method.Invoke(reporter, new object[] { null, EventArgs.Empty });
    }
    catch (TargetInvocationException exception)
    {
        throw exception.InnerException ?? exception;
    }
}

static object GetField(object target, string name) => Field(target.GetType(), name).GetValue(target);

static void SetField(object target, string name, object value) => Field(target.GetType(), name).SetValue(target, value);

static FieldInfo Field(Type type, string name)
{
    for (Type cursor = type; cursor != null; cursor = cursor.BaseType)
    {
        FieldInfo field = cursor.GetField(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
        if (field != null)
            return field;
    }
    throw new InvalidOperationException(name + " was not found");
}

static bool TryInt(JsonElement item, string name, out int value)
{
    value = 0;
    return item.TryGetProperty(name, out var prop) && prop.TryGetInt32(out value);
}

static bool TryLong(JsonElement item, string name, out long value)
{
    value = 0;
    return item.TryGetProperty(name, out var prop) && prop.TryGetInt64(out value);
}

static bool TryBits(JsonElement item, string name, out float value)
{
    value = 0;
    if (!item.TryGetProperty(name, out var prop) || prop.ValueKind != JsonValueKind.String)
        return false;
    var text = prop.GetString();
    if (text == null || text.Length != 8 || !uint.TryParse(text, NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture, out var bits))
        return false;
    value = BitConverter.UInt32BitsToSingle(bits);
    return true;
}

static bool FloatBitsEqual(float left, float right) =>
    BitConverter.SingleToInt32Bits(left) == BitConverter.SingleToInt32Bits(right);

static double FloatBinCenterSeconds(float target)
{
    float down = MathF.BitDecrement(target);
    float up = MathF.BitIncrement(target);
    double low = ((double)down + target) * 0.5;
    double high = ((double)target + up) * 0.5;
    return (low + high) * 0.5;
}

static string Git(string checkout, string command, string arg)
{
    var run = System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo
    {
        FileName = "git",
        ArgumentList = { "-C", checkout, command, arg },
        RedirectStandardOutput = true,
        UseShellExecute = false,
    });
    if (run == null)
        return "";
    string text = run.StandardOutput.ReadToEnd().Trim();
    run.WaitForExit();
    return run.ExitCode == 0 ? text : "";
}

/// One static monitor as `AddMonitors` built it, in `GetName` order.
sealed class MonitorFigure
{
    public string name { get; set; }
    public string friendly_name { get; set; }
    public string value_bits { get; set; }
    public string text { get; set; }
    public string friendly_value { get; set; }
}

/// One volatile monitor's two static parts: its friendly name and the literal
/// suffix `GetFriendlyValue` appends to the value. The value itself is not
/// recorded, so the fixture stays reproducible across runs.
sealed class VolatileFriendly
{
    public string name { get; set; }
    public string friendly_name { get; set; }
    public string format { get; set; }
}

/// One registered Stat, in `RegisterStatsManagerRegionStatistics` order.
sealed class ManagedFigure
{
    public string name { get; set; }
    public string unit { get; set; }
    public string value_bits { get; set; }
    public string text { get; set; }
}
