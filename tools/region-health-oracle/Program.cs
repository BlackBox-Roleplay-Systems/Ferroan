// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Records what the pinned `Scene.GetHealth` answers over a grid of frame,
// packet and login ages, so `ferroan_scene::frame_health`'s arithmetic is
// compared against the pin's own and not against a reading of it.
//
// `GetHealth` (Scene.cs 6038-6115 at Pin10 7dbaf74dd6) reads five fields and
// nothing else: `m_firstHeartbeat` (504), `m_lastFrameTick` (407),
// `m_lastIncoming` (447), `m_lastOutgoing` (448) and `m_LastLogin` (445). The
// object is allocated without one, the way the remote-admin oracle allocates
// its plugin, because the constructor needs a region, a module graph and a host.
//
// Two things the grid does not do, and why:
//
// - No case has a frame age past 5000 ms. `GetHealth` calls `CheckHeartbeat`
//   (6062) before its startup branch, and `CheckHeartbeat` calls `Start()`
//   (6139-6140) when the frame tick is more than 5000 ms old. On an
//   uninitialised object `m_isRunning` is false, so `Start()` does not return
//   at its guard (1651-1652) and reaches `m_sceneGraph.ProcessPhysicsPreSimulation()`
//   (1683) on a null graph: a `NullReferenceException` that is an artifact of
//   the allocation and not of the pin. On a real scene `m_isRunning` is true
//   and `Start()` returns at once, which is why the watchdog never restarts
//   anything (docs/found/Q805.md records it). The highest frame age here is
//   4500 ms, inside the 4000 ms window's far side and under the watchdog.
// - No case is recorded while `Util.EnvironmentTickCount()` is below 300000 ms.
//   An unwritten stamp is 0 (877-878), and `EnvironmentTickCountSubtract(0)` is
//   the current tick, so an unwritten stamp reads stale only once the tick has
//   passed the longest window, 240000 ms. A host less than five minutes out of
//   boot would answer the "unwritten" cases as fresh ones.

using System.Diagnostics;
using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;

using OpenSim.Framework;
using OpenSim.Region.Framework.Scenes;

string WantPin = ReferencePins.Revision("OpenSim-Tranquillity");
CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;

if (args.Length != 1)
{
    Console.Error.WriteLine("usage: RegionHealthOracle <output-directory>");
    return 1;
}

string root = Environment.GetEnvironmentVariable("FERROAN_REF");
if (string.IsNullOrEmpty(root))
{
    string home = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
    root = Path.Combine(home, "Git", "reference");
}
string checkout = Path.Combine(root, "OpenSim-Tranquillity");
if (Git(checkout, "rev-parse", "HEAD") != WantPin)
{
    Console.Error.WriteLine($"Tranquillity pin mismatch: {Git(checkout, "rev-parse", "HEAD")} is not {WantPin}");
    return 1;
}
if (Git(checkout, "status", "--porcelain").Length != 0)
{
    Console.Error.WriteLine("the Tranquillity checkout is dirty");
    return 1;
}

// The five fields `GetHealth` reads, by the names the pin gives them.
FieldInfo First = Field(typeof(Scene), "m_firstHeartbeat");
FieldInfo Frame = Field(typeof(Scene), "m_lastFrameTick");
FieldInfo Incoming = Field(typeof(Scene), "m_lastIncoming");
FieldInfo Outgoing = Field(typeof(Scene), "m_lastOutgoing");
FieldInfo Login = Field(typeof(Scene), "m_LastLogin");
MethodInfo Health = typeof(Scene).GetMethod(
    "GetHealth",
    BindingFlags.Public | BindingFlags.Instance,
    binder: null,
    types: new[] { typeof(int).MakeByRefType(), typeof(string).MakeByRefType() },
    modifiers: null);
if (Health is null)
{
    Console.Error.WriteLine("Scene has no GetHealth(out int, out string)");
    return 1;
}

Scene scene = (Scene)RuntimeHelpers.GetUninitializedObject(typeof(Scene));

// Warm the method up so the first recorded case is not the JIT's.
Warm(scene, First, Frame, Incoming, Outgoing, Login, Health);

var cases = new List<Case>();
foreach (Case want in Grid())
{
    string error;
    Case got = Run(scene, First, Frame, Incoming, Outgoing, Login, Health, want, out error);
    if (got is null)
    {
        Console.Error.WriteLine($"{want.name}: {error}");
        return 1;
    }
    cases.Add(got);
}

var document = new Document
{
    pin = WantPin,
    source = "Source/OpenSim.Region.Framework/Scenes/Scene.cs",
    method = "Scene.GetHealth",
    lines = "6038-6115",
    clock = "Util.EnvironmentTickCount (Util.cs 3620-3623): Environment.TickCount & 0x3fffffff",
    subtract = "Util.EnvironmentTickCountSubtract (Util.cs 3635-3639, and the one-argument overload GetHealth calls at 3647-3650)",
    runtime = RuntimeInformation.FrameworkDescription,
    allocation = "RuntimeHelpers.GetUninitializedObject; the constructor needs a region, a module graph and a host",
    frame_age_ceiling_ms = 4500,
    note = "An age is milliseconds past the stamp `Util.EnvironmentTickCount()` read immediately before the call. Every case was recorded on an attempt where that tick had not moved by the time the call returned, so the ages the method subtracted are the ages recorded here. A stamp the pin has never written is 0 (Scene.cs 877-878) and reads as an age of the current tick, which is why the unwritten cases need a host more than 300000 ms out of boot.",
    cases = cases,
};

string json = JsonSerializer.Serialize(document, new JsonSerializerOptions { WriteIndented = true });
Directory.CreateDirectory(args[0]);
File.WriteAllText(Path.Combine(args[0], "health.json"), json + "\n");
Console.Out.WriteLine($"wrote {cases.Count} cases");
return 0;

static void Warm(
    Scene scene,
    FieldInfo first,
    FieldInfo frame,
    FieldInfo incoming,
    FieldInfo outgoing,
    FieldInfo login,
    MethodInfo health)
{
    int now = Util.EnvironmentTickCount();
    first.SetValue(scene, false);
    frame.SetValue(scene, now);
    incoming.SetValue(scene, now);
    outgoing.SetValue(scene, now);
    login.SetValue(scene, now);
    object[] arguments = { 0, string.Empty };
    health.Invoke(scene, arguments);
}

/// The grid. Every branch of 6038-6115 and both sides of every window it
/// subtracts against: the frame's 4000 (6072), the two packet stamps' 6000
/// (6078, 6084) and the login's 240000 (6109).
static IEnumerable<Case> Grid()
{
    yield return Make("first_heartbeat", first: true, frame: 0, incoming: 0, outgoing: 0, login: 0);
    yield return Make("both_packet_stamps_unwritten", frame: 0, incomingUnwritten: true, outgoingUnwritten: true);
    yield return Make("only_incoming_written", frame: 0, incoming: 100, outgoingUnwritten: true);
    yield return Make("only_outgoing_written", frame: 0, outgoing: 100, incomingUnwritten: true);
    yield return Make("every_stamp_fresh_no_login", frame: 0, incoming: 0, outgoing: 0, loginUnwritten: true);
    yield return Make("every_stamp_fresh_with_a_login", frame: 0, incoming: 0, outgoing: 0, login: 0);
    yield return Make("frame_inside_its_window", frame: 3900, loginUnwritten: true);
    yield return Make("frame_at_its_window", frame: 4000, loginUnwritten: true);
    yield return Make("frame_past_its_window", frame: 4100, loginUnwritten: true);
    yield return Make("frame_under_the_watchdog", frame: 4500, loginUnwritten: true);
    yield return Make("incoming_inside_its_window", incoming: 5900, loginUnwritten: true);
    yield return Make("incoming_at_its_window", incoming: 6000, loginUnwritten: true);
    yield return Make("incoming_past_its_window", incoming: 6100, loginUnwritten: true);
    yield return Make("outgoing_inside_its_window", outgoing: 5900, loginUnwritten: true);
    yield return Make("outgoing_at_its_window", outgoing: 6000, loginUnwritten: true);
    yield return Make("outgoing_past_its_window", outgoing: 6100, loginUnwritten: true);
    yield return Make("login_inside_its_window", frame: 0, incoming: 0, outgoing: 0, login: 239000);
    yield return Make("login_at_its_window", frame: 0, incoming: 0, outgoing: 0, login: 240000);
    yield return Make("login_past_its_window", frame: 0, incoming: 0, outgoing: 0, login: 241000);
    // A negative age is a stamp in the future. The pin's subtract turns the
    // negative difference into `diff + 2^30`, a large positive one, so it reads
    // stale; a port that kept the signed difference would read it as inside
    // every window. The login carries it and not the frame, because a frame
    // stamp past 5000 ms would reach `CheckHeartbeat`'s `Start()`.
    yield return Make("a_future_login_reads_stale", frame: 0, incoming: 0, outgoing: 0, login: -1000);
    yield return Make("frame_stale_packet_threads_alive", frame: 4500, incoming: 4500, outgoing: 4500, loginUnwritten: true);
    yield return Make("only_the_frame_fresh", frame: 0, incoming: 7000, outgoing: 7000, loginUnwritten: true);
    yield return Make("nothing_fresh", frame: 4500, incoming: 7000, outgoing: 7000, loginUnwritten: true);
}

static Case Make(
    string name,
    bool first = false,
    int frame = 0,
    int incoming = 0,
    int outgoing = 0,
    int login = 0,
    bool incomingUnwritten = false,
    bool outgoingUnwritten = false,
    bool loginUnwritten = false) =>
    new()
    {
        name = name,
        first_heartbeat = first,
        frame_age_ms = frame,
        incoming_age_ms = incoming,
        outgoing_age_ms = outgoing,
        login_age_ms = login,
        incoming_unwritten = incomingUnwritten,
        outgoing_unwritten = outgoingUnwritten,
        login_unwritten = loginUnwritten,
    };

/// Stamp the five fields for one case, call `GetHealth`, and accept the reading
/// only from an attempt where `Util.EnvironmentTickCount()` did not move across
/// the call: the method reads the tick once per window, so a tick that moved
/// would give the four windows four different instants.
static Case Run(
    Scene scene,
    FieldInfo first,
    FieldInfo frame,
    FieldInfo incoming,
    FieldInfo outgoing,
    FieldInfo login,
    MethodInfo health,
    Case want,
    out string error)
{
    error = null;
    for (int attempt = 0; attempt < 500; attempt++)
    {
        int now = Util.EnvironmentTickCount();
        if (now < 300000)
        {
            error = $"Environment.TickCount is {now} ms, under the 300000 ms an unwritten stamp needs to read stale";
            return null;
        }
        if (want.frame_age_ms > 4500 && !want.first_heartbeat)
        {
            error = $"a frame age of {want.frame_age_ms} ms past CheckHeartbeat's 5000 ms would call Start()";
            return null;
        }
        first.SetValue(scene, want.first_heartbeat);
        frame.SetValue(scene, Stamp(now, want.frame_age_ms));
        incoming.SetValue(scene, want.incoming_unwritten ? 0 : Stamp(now, want.incoming_age_ms));
        outgoing.SetValue(scene, want.outgoing_unwritten ? 0 : Stamp(now, want.outgoing_age_ms));
        login.SetValue(scene, want.login_unwritten ? 0 : Stamp(now, want.login_age_ms));

        object[] arguments = { 0, string.Empty };
        int answered = (int)health.Invoke(scene, arguments);
        int flags = (int)arguments[0];
        string message = (string)arguments[1];

        if (Util.EnvironmentTickCount() != now)
        {
            continue;
        }
        return new Case
        {
            name = want.name,
            first_heartbeat = want.first_heartbeat,
            frame_age_ms = want.frame_age_ms,
            incoming_age_ms = want.incoming_age_ms,
            outgoing_age_ms = want.outgoing_age_ms,
            login_age_ms = want.login_age_ms,
            incoming_unwritten = want.incoming_unwritten,
            outgoing_unwritten = want.outgoing_unwritten,
            login_unwritten = want.login_unwritten,
            tick_ms = now,
            health = answered,
            flags = flags,
            message = message,
        };
    }
    error = "the tick moved across every one of 500 attempts";
    return null;
}

/// The stamp that makes `Util.EnvironmentTickCountSubtract(stamp)` answer `age`
/// at tick `now`, in the pin's own 30-bit wrap.
static int Stamp(int now, int age) => (now - age) & 0x3fffffff;

static FieldInfo Field(Type type, string name)
{
    for (Type walk = type; walk is not null; walk = walk.BaseType)
    {
        FieldInfo field = walk.GetField(
            name,
            BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly);
        if (field is not null)
        {
            return field;
        }
    }
    throw new InvalidOperationException($"{type.Name} has no field {name}");
}

static string Git(string directory, params string[] arguments)
{
    var start = new ProcessStartInfo("git", arguments)
    {
        WorkingDirectory = directory,
        RedirectStandardOutput = true,
        RedirectStandardError = true,
        UseShellExecute = false,
    };
    using Process process = Process.Start(start);
    string output = process.StandardOutput.ReadToEnd();
    process.WaitForExit();
    if (process.ExitCode != 0)
    {
        return process.StandardError.ReadToEnd();
    }
    return output.Trim();
}

/// One recorded case. The ages are what the method subtracted; the readout is
/// what it answered.
sealed class Case
{
    public string name { get; set; }
    public bool first_heartbeat { get; set; }
    public int frame_age_ms { get; set; }
    public int incoming_age_ms { get; set; }
    public int outgoing_age_ms { get; set; }
    public int login_age_ms { get; set; }
    public bool incoming_unwritten { get; set; }
    public bool outgoing_unwritten { get; set; }
    public bool login_unwritten { get; set; }
    public int tick_ms { get; set; }
    public int health { get; set; }
    public int flags { get; set; }
    public string message { get; set; }
}

sealed class Document
{
    public string pin { get; set; }
    public string source { get; set; }
    public string method { get; set; }
    public string lines { get; set; }
    public string clock { get; set; }
    public string subtract { get; set; }
    public string runtime { get; set; }
    public string allocation { get; set; }
    public int frame_age_ceiling_ms { get; set; }
    public string note { get; set; }
    public List<Case> cases { get; set; }
}