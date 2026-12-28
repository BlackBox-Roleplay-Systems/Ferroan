// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The script oracle (P4.19). A real Phlox engine on a Tranquillity test scene,
// through the pin's Tests/InWorldz.Phlox.Tests/SchedulerHarness.cs, with
// DoWork pumped by hand.
//
// Every recording is one recording set: a RecordingSet subclass in its own
// file under Sets/, found by reflection (RecordingSet.Discover) and run in
// ordinal order of its name. No list here names them. A set called <name>
// writes <name>.txt (the recording), the input files it lists (its script, a
// case list), and <name>.sha256, the SHA-256 of <name>.txt alone, so two sets
// never share a digest line. Each set's file says what its run records. A set
// whose recording names the platform it was taken on (`PlatformRecorded`) is
// kept as committed and not compared on any other host, generate and verify
// alike (Q335's bits recording). A set whose recording names the arithmetic
// path it was taken on (`ArithmeticRecorded`) is kept the same way on any host
// that answers the other path (Q338's two rot-first-bits recordings).
//
// The runs execute under the server's culture, en-US (Culture.cs 84), which
// llToUpper and llToLower read. --yengine stands YEngine up first, as a region
// running both engines does; the files must not change. verify also fails on a
// file in the directory that no set writes, other than README.md.
//
// Q853 records those sets through child processes rather than through this one.
// The parent starts several children, each of which takes a share of the sets
// from a work queue under the run root, and this process keeps what decides the
// run: the digests, the check for a file no set writes and the one verdict.
// RunPlan.cs reads the arguments and the environment; SideBySide.cs holds the
// queue, the parent and the children. `--jobs` and FERROAN_SCRIPT_ORACLE_JOBS
// say how many children, `--only` takes a part of a run, and
// FERROAN_SCRIPT_ORACLE_SET_TIMEOUT bounds one set.

using System.Runtime.InteropServices;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    // The fields the Rust compare places its prim and viewers with.
    private static readonly UUID Source = new("00000000-0000-0000-0000-000000001111");
    private static readonly UUID Owner = new("00000000-0000-0000-0000-000000002222");
    private static readonly UUID NearId = new("00000000-0000-0000-0000-000000003333");
    private static readonly UUID FarId = new("00000000-0000-0000-0000-000000004444");
    private const string PrimName = "Prim";
    private static readonly Vector3 PrimAt = new(12.5f, 40f, 23f);
    private static readonly Vector3 NearAt = new(12.5f, 50f, 23f);
    private static readonly Vector3 FarAt = new(100f, 200f, 23f);

    // The culture the server runs under, the one Culture.cs sets.
    private static readonly CultureInfo ServerCulture = new("en-US", false);

    private static readonly TimeSpan Cap = TimeSpan.FromSeconds(120);

    private static int Main(string[] args)
    {
        // The zone the local-time recording (Q567) pins: TimeZoneInfo.Local
        // is cached per process, so the zone is set before any set can read
        // it, and generate and verify run under it whatever the caller's
        // environment holds. The other sets record no wall-clock text, so
        // their files do not move with it (regenerating every set and
        // diffing proves that).
        Environment.SetEnvironmentVariable("TZ", "Europe/Berlin");
        string[] rest = args.Where(a => a != "--yengine").ToArray();
        // `hostlock` is the tool's own witness for the whole-host lock two runs
        // on one computer take turns with (Q840): probe says who holds it, hold
        // keeps it for a while so a kill witnesses the system's release, and
        // wait proves a second run queues instead of colliding. It is dispatched
        // before the generate/verify validation because it takes a different
        // shape of argument.
        if (rest.Length > 0 && rest[0] == "hostlock") return HostLock.RunTool(rest);
        // `tapwitness` is the tool's own witness for the loss test in EventTap
        // (Q853): it holds the work-arrived hook over a dataserver answer posted from
        // another thread, lets a short handler finish inside one pass, and answers on
        // whether the pass declared the event lost or returned normally with nothing
        // recorded. Dispatched before the plan for the reason `hostlock` is — it takes
        // a different shape of argument — and it sets its own working directory.
        if (rest.Length > 0 && rest[0] == "tapwitness") return TapWitness.Run(rest);
        // Everything else is one run's plan (Q853): the action, the fixture
        // directory and the revision as before, and the children the run starts,
        // the sets `--only` takes and the per-set bound. A child is this same
        // executable started again with `--child` and `--run-root`.
        RunPlan plan;
        try
        {
            plan = RunPlan.Parse(args);
        }
        catch (UsageProblem e)
        {
            Console.Error.WriteLine("script oracle: " + e.Message);
            Console.Error.WriteLine(RunPlan.Usage);
            return 2;
        }
        // The server's culture: Culture.cs 84 and 99-107 set
        // CultureInfo("en-US", false) on the thread and as
        // DefaultThreadCurrentCulture, and llToUpper and llToLower read it
        // (LSLSystemAPI.cs 15569-15570, no Invariant). The plan's row says
        // the harness culture is en-US (PHASE4-FUNCTIONS-PURE.md, question 5).
        CultureInfo.DefaultThreadCurrentCulture = ServerCulture;
        CultureInfo.CurrentCulture = ServerCulture;
        // The assembly folder is this run's working directory, parent and children
        // alike: the pin's SceneHelpers loads its service assemblies by bare dll
        // name from there (SceneHelpers.cs 102 and 220, through ServerUtils.LoadPlugin's
        // Assembly.LoadFrom, 240), and a bare name is resolved against the working
        // directory. Measured in Q853's first side-by-side probe: a child started in
        // a folder of its own got no inventory service and the scene would not build
        // ("Unable to proceed. Please make sure your ini files in config-include are
        // updated according to .example's"). Here the child sets the directory
        // itself, so it does not depend on where its parent started it, and the
        // parent starts every child in the same folder in any case.
        //
        // The working directory being the assembly folder no longer decides where
        // the saved state goes (Q853's review): the tool's harness wrapper points
        // every engine the child builds at a folder of the child's own under its
        // work folder (WorkerState.cs), and the shared file the folder's default
        // used to name is never opened and never deleted. The old shared database
        // outlived the run that wrote it — a row is keyed by the item id and the
        // asset id, so a set that rez's under ids of its own restored the script a
        // previous run left where it stopped instead of starting it fresh — and
        // emptying it before a child started destroyed another run's live database
        // under it (WorkerState.cs carries both measurements). The sets that need a
        // folder of their own still take one, their hook running after the
        // wrapper's (Sets/OsslLinkInventory.cs).
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        if (plan.IsChild) return ChildRun.Run(plan);

        Collected collected;
        try
        {
            collected = ParentRun.Collect(plan);
        }
        catch (HostContentionException e)
        {
            // A fixed port or the host lock is held by another program on this
            // host. The run recorded nothing, so the stop is not a difference to
            // the recording; the code is the one the Rust runner names (Q840).
            Console.Error.WriteLine("script oracle: " + e.Message);
            return HostLock.ContentionExitCode;
        }
        catch (Exception e)
        {
            Console.Error.WriteLine("script oracle: " + e);
            return 1;
        }
        // A child that failed, or one that hung past its bound and was stopped
        // through the pid the parent recorded, is named by the parent and answered
        // for here. The run stops, and `generate` writes nothing for it (Q853).
        if (collected.ExitCode != 0) return collected.ExitCode;
        string action = plan.Action;
        string directory = plan.Directory;
        List<RecordingSet> sets = collected.Selected;
        var files = collected.Files;
        var kept = collected.Kept;
        // The files of the sets whose recording carries the clock's own words
        // (`ClockRecorded`). Their comparison is masked, not skipped: see
        // SameClockMasked and CommittedDigest.
        var clocked = collected.Clocked;
        var written = new HashSet<string>(StringComparer.Ordinal) { "README.md" };
        foreach (string name in kept) written.Add(name);
        foreach (var (name, _) in files)
        {
            if (!RecordingSet.IsFileName(name) || !written.Add(name))
            {
                Console.Error.WriteLine($"script oracle: {name} is not a usable file name or two sets write it");
                return 1;
            }
        }
        // The check for files no set writes is a whole run's, and a part of a run
        // cannot make it (Q853). It compares the folder against every set's files,
        // and a part knows the files of the sets it took and nothing of the
        // others' — not even their inputs, which a set does not all list before it
        // records: `RegionSayOwnerSay.cs` yields as its `Inputs` (260) the list its
        // own sections fill one by one (246 declares it, 857-858 add to it), so the
        // list is empty until `Record` has run.
        // Naming the committed files of the sets a part did not take as strays
        // would be a fault of this run and not of the folder. So a part reports no
        // stray, and says it did not look.
        string[] strays = collected.Partial || !Directory.Exists(directory)
            ? Array.Empty<string>()
            : Directory.GetFiles(directory).Select(Path.GetFileName).Where(n => !written.Contains(n))
                .OrderBy(n => n, StringComparer.Ordinal).ToArray();
        if (collected.Partial)
            Console.WriteLine(
                "script oracle: a part of a run does not check the folder for files no recording set writes; "
                + "that check is a whole run's.");

        if (action == "generate")
        {
            Directory.CreateDirectory(directory);
            foreach (var (name, bytes) in files) File.WriteAllBytes(Path.Combine(directory, name), bytes);
            foreach (string stray in strays)
                Console.Error.WriteLine($"script oracle: {stray} is not written by any recording set; remove it");
            Console.WriteLine(collected.Partial
                ? $"script oracle: wrote {directory} ({sets.Count} of {collected.All.Count} recording sets — a part of a run, and no evidence for a whole run)"
                : $"script oracle: wrote {directory} ({sets.Count} recording sets)");
            return 0;
        }
        int failures = 0;
        foreach (var (name, bytes) in files)
        {
            string path = Path.Combine(directory, name);
            bool same;
            string problem = "differs from this run";
            if (!clocked.Contains(name))
            {
                same = SameBytes(path, bytes);
            }
            else if (name.EndsWith(".txt", StringComparison.Ordinal))
            {
                // The clock's own words move with every run, so they are masked
                // on both sides and every other line is compared byte for byte.
                same = SameClockMasked(path, bytes);
            }
            else
            {
                // The digest of a clock recording cannot be compared against
                // this run's either: this run's clock words are not the
                // committed recording's. What the pair owes is its own
                // consistency, which is the digest of the recording on disk.
                same = CommittedDigest(path, directory);
                problem = "is not the digest of the recording beside it";
            }
            if (!same)
            {
                Console.Error.WriteLine($"script oracle: {name} {problem}");
                failures++;
            }
        }
        foreach (string stray in strays)
        {
            Console.Error.WriteLine($"script oracle: {stray} is not written by any recording set");
            failures++;
        }
        if (failures != 0) return 1;
        Console.WriteLine(collected.Partial
            ? $"script oracle: {directory} matches ({sets.Count} of {collected.All.Count} recording sets — a part of a run, and no evidence for a whole run)"
            : $"script oracle: {directory} matches ({sets.Count} recording sets)");
        return 0;
    }

    /// <summary>
    /// Whether the file at <paramref name="path"/> holds exactly <paramref name="want"/>. It reads at most one byte
    /// more than <paramref name="want"/>, so an oversized file is a mismatch and is never read whole.
    /// </summary>
    private static bool SameBytes(string path, byte[] want)
    {
        try
        {
            using var file = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read);
            byte[] got = new byte[want.Length + 1];
            int filled = 0;
            while (filled < got.Length)
            {
                int n = file.Read(got, filled, got.Length - filled);
                if (n == 0) break;
                filled += n;
            }
            return filled == want.Length && got.AsSpan(0, filled).SequenceEqual(want);
        }
        catch (IOException)
        {
            return false;
        }
        catch (UnauthorizedAccessException)
        {
            return false;
        }
    }

    /// <summary>
    /// The largest clock-bearing file the tool will read whole. Every recording
    /// under `fixtures/script-oracle` is a few hundred kilobytes at most; the
    /// cap is why a wrong path or a substituted file is a mismatch and never a
    /// read of the whole disk, the same reason <see cref="SameBytes"/> reads at
    /// most one byte more than it wants.
    /// </summary>
    private const long ClockMaskCap = 16L * 1024 * 1024;

    private static readonly byte[] ClockLinePrefix = Encoding.ASCII.GetBytes("clock ");

    private static readonly byte[] ClockMaskedLine = Encoding.ASCII.GetBytes("clock *");

    /// <summary>Whether <paramref name="bytes"/> holds <paramref name="prefix"/> at <paramref name="offset"/>.</summary>
    private static bool HoldsAt(byte[] bytes, int offset, byte[] prefix)
    {
        if (bytes.Length - offset < prefix.Length) return false;
        for (int i = 0; i < prefix.Length; i++)
        {
            if (bytes[offset + i] != prefix[i]) return false;
        }
        return true;
    }

    /// <summary>
    /// Whether the file at <paramref name="path"/> holds the same recording as
    /// <paramref name="want"/> once every line that begins `clock ` is replaced
    /// by `clock *` on both sides.
    /// <para>
    /// The mask keeps the line's place and nothing of its content. What the
    /// comparison still proves is every other line — the sections, the case
    /// names, the deterministic answers and the ids — in order, and that the
    /// clock lines are there at all: the same number of them, at the same
    /// positions in the file. What it cannot prove is the shape of one or the
    /// numbers inside it, and both are the replay's: the recorded instants are
    /// what let a port recompute the arithmetic at the pin's own time, and the
    /// replay parses each line strictly, which a byte comparison of two runs
    /// taken minutes apart never could.
    /// </para>
    /// </summary>
    private static bool SameClockMasked(string path, byte[] want)
    {
        byte[] got = ReadBounded(path);
        return got != null && MaskClockLines(got).SequenceEqual(MaskClockLines(want));
    }

    /// <summary>
    /// The whole of the file at <paramref name="path"/>, or null when it is
    /// missing, longer than <see cref="ClockMaskCap"/>, or shorter than the
    /// length the open stream reported.
    /// <para>
    /// The length is read off the stream before the buffer is allocated,
    /// which is the whole point of the cap. `File.ReadAllBytes` sizes its own
    /// buffer from the file, so a length tested after it has run would not stop
    /// a substituted multi-gigabyte recording from being read whole — the bound
    /// would document a protection it did not give. Both of this guard's two
    /// reads go through here, so the mask and the digest are bounded the same
    /// way and <see cref="SameBytes"/>'s "reads at most one byte more than it
    /// wants" habit is kept rather than imitated.
    /// </para>
    /// </summary>
    private static byte[] ReadBounded(string path)
    {
        try
        {
            using var file = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read);
            if (file.Length > ClockMaskCap) return null;
            byte[] got = new byte[file.Length];
            int filled = 0;
            while (filled < got.Length)
            {
                int n = file.Read(got, filled, got.Length - filled);
                if (n == 0) break;
                filled += n;
            }
            return filled == got.Length ? got : null;
        }
        catch (IOException)
        {
            return null;
        }
        catch (UnauthorizedAccessException)
        {
            return null;
        }
    }

    /// <summary>
    /// The recording with every line that begins `clock ` replaced by
    /// `clock *`, newlines kept exactly where they were. A line is bounded by
    /// the next newline, so the mask cannot run past one, and a recording that
    /// begins some other line with those six bytes is masked the same way on
    /// both sides and still compares.
    /// </summary>
    private static byte[] MaskClockLines(byte[] bytes)
    {
        var masked = new List<byte>(bytes.Length + 16);
        int start = 0;
        for (int i = 0; i <= bytes.Length; i++)
        {
            if (i < bytes.Length && bytes[i] != (byte)'\n') continue;
            int length = i - start;
            if (HoldsAt(bytes, start, ClockLinePrefix)) masked.AddRange(ClockMaskedLine);
            else masked.AddRange(bytes[start..(start + length)]);
            if (i < bytes.Length) masked.Add((byte)'\n');
            start = i + 1;
        }
        return masked.ToArray();
    }

    /// <summary>
    /// Whether the `<set>.sha256` at <paramref name="path"/> is the SHA-256 of
    /// the recording beside it in <paramref name="directory"/>. A clock
    /// recording's digest cannot be compared against this run's, because this
    /// run's clock words are not the committed recording's; what the pair owes
    /// is its own consistency, which is also what
    /// `crates/ferroan-scripting/tests/script_oracle_digests.rs` walks and what
    /// this checks at the tool's end.
    /// <para>
    /// Both files go through <see cref="ReadBounded"/>, so a missing recording,
    /// a substituted one and one longer than <see cref="ClockMaskCap"/> are each
    /// a mismatch rather than an allocation.
    /// </para>
    /// </summary>
    private static bool CommittedDigest(string path, string directory)
    {
        string recording = Path.Combine(directory, Path.GetFileNameWithoutExtension(path) + ".txt");
        byte[] bytes = ReadBounded(recording);
        byte[] got = ReadBounded(path);
        if (bytes == null || got == null) return false;
        byte[] want = Encoding.ASCII.GetBytes(Hex(SHA256.HashData(bytes)) + "\n");
        return got.Length == want.Length && got.SequenceEqual(want);
    }

    private static TestClient Viewer(SchedulerHarness h, UUID id, Vector3 at)
    {
        var sp = SceneHelpers.AddScenePresence(h.Scene, id);
        sp.AbsolutePosition = at;
        if (Vector3.Distance(sp.AbsolutePosition, at) > 0.01f)
            throw new InvalidOperationException("viewer " + id + " is at " + sp.AbsolutePosition + ", not " + at);
        return (TestClient)sp.ControllingClient;
    }

    // ── Helpers ───────────────────────────────────────────────────────────────

    /// <summary>
    /// A harness for the runs driven by lines of chat (P4.19g's reset and P4.19d's sensors): the chat
    /// throttle off, so that only the run's own throttle can put a script to sleep, and no per-script
    /// listen-event cap, so the driving lines are never refused whatever the clock or a rate window
    /// does.
    /// </summary>
    private static SchedulerHarness ResetHarness(bool yengine)
    {
        var h = new SchedulerHarness(
            cfg => cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", "false"), withYEngine: yengine);
        RequireEngines(h, yengine);
        h.Engine.ListenManager.MaxListenEventsPerSecond = 0;
        return h;
    }

    /// <summary>One line of chat on the driving channel, as a resident would say it.</summary>
    private static void Drive(SchedulerHarness h, string message)
        => h.Scene.SimChat(message, ChatTypeEnum.Region, 7, h.Prim.AbsolutePosition, "tester", UUID.Random(), false);

    /// <summary>The lines the script said on channel 0, in order. The driving lines are on channel 7.</summary>
    private static string[] ScriptLines(SchedulerHarness h)
        => h.SaidOn.Where(s => s.Channel == 0).Select(s => s.Message).ToArray();

    private static int CountSaid(SchedulerHarness h, string line)
        => h.SaidOn.Count(s => s.Channel == 0 && s.Message == line);

    private static PhloxExecutionScheduler ExeScheduler(SchedulerHarness h)
        => (PhloxExecutionScheduler)h.Engine.GetType()
            .GetField("m_ExeScheduler", BindingFlags.NonPublic | BindingFlags.Instance)!
            .GetValue(h.Engine)!;

    private static int TimerHandles(PhloxExecutionScheduler exe)
    {
        var handles = exe.GetType().GetField("m_TimerHandles", BindingFlags.NonPublic | BindingFlags.Instance)!
            .GetValue(exe);
        return ((ICollection)handles).Count;
    }

    /// <summary>The min-delay wakes the scheduler has armed, one per script at most (TrackMinDelayWake).</summary>
    private static int MinDelayWakes(PhloxExecutionScheduler exe)
    {
        var handles = exe.GetType().GetField("m_MinDelayHandles", BindingFlags.NonPublic | BindingFlags.Instance)!
            .GetValue(exe);
        return ((ICollection)handles).Count;
    }

    /// <summary>
    /// Waits for the engine's per-prim delivery lanes to empty. The object events
    /// the scene raises (a grab, a changed event) reach the scheduler through a
    /// thread pool work item per prim (PhloxEngine.PostObjectEvent), counted in
    /// ObjectPostsInFlight - the seam the engine exposes so a test does not read
    /// a queue while a post is still on its way. A pump that ran a handler before
    /// the lane had posted it would run it before the tap wrapped its Completed,
    /// so every stimulus is followed by this wait.
    /// </summary>
    internal static void LanesDrained(PhloxEngine engine)
    {
        var until = DateTime.UtcNow + Cap;
        while (engine.ObjectPostsInFlight > 0)
        {
            if (DateTime.UtcNow >= until)
                throw new InvalidOperationException("script oracle: an object event is still in flight after the wait");
            Thread.Sleep(1);
        }
    }

    private static int ResetSleeps(SchedulerHarness h, UUID item) => h.ApiFor(item).ResetSleepCount;

    private static void Require(bool ok, string problem)
    {
        if (!ok) throw new InvalidOperationException("script oracle run: " + problem);
    }

    private static void RequireEngines(SchedulerHarness h, bool yengine)
    {
        if (yengine != (h.YEngine != null))
            throw new InvalidOperationException("YEngine is " + (h.YEngine != null ? "up" : "not up") + " on the scene");
        if (yengine) Console.WriteLine("script oracle: YEngine is on the scene, registered before Phlox");
    }

    private static void Line(StringBuilder sb, string line) => sb.Append(line).Append('\n');

    private static string V(Vector3 v) => F(v.X) + " " + F(v.Y) + " " + F(v.Z);

    private static string F(float f) => f.ToString("R", CultureInfo.InvariantCulture);

    internal static string Hex(byte[] bytes) => Convert.ToHexString(bytes).ToLowerInvariant();

    // ── The platform a recording names (Q335) ────────────────────────────────

    /// <summary>
    /// This host in the form a platform-recording names it. The hardware sqrt's
    /// NaN sign is the platform's — .NET's Math.Sqrt is the hardware sqrt with no
    /// domain check — so `expr-bits.txt` records where it was taken and the tool
    /// guards that file on any other platform.
    /// </summary>
    internal static string HostPlatform()
    {
        string os = RuntimeInformation.IsOSPlatform(OSPlatform.Linux)
            ? "linux"
            : RuntimeInformation.IsOSPlatform(OSPlatform.OSX)
                ? "osx"
                : RuntimeInformation.IsOSPlatform(OSPlatform.Windows)
                    ? "windows"
                    : RuntimeInformation.OSDescription;
        string arch = RuntimeInformation.OSArchitecture switch
        {
            Architecture.X64 => "x86_64",
            Architecture.Arm64 => "aarch64",
            _ => RuntimeInformation.OSArchitecture.ToString().ToLowerInvariant(),
        };
        return os + "-" + arch;
    }

    /// <summary>
    /// How much of a recording the platform probe reads. The probe needs the first
    /// two lines, which the tool writes itself and which together run to a few tens
    /// of bytes, so the bound is headroom rather than a guess at the size. It is
    /// what keeps this read bounded the way <see cref="SameBytes"/> bounds the
    /// compare: the probe runs before the compare, on the one file the tool branches
    /// on, and an unbounded read here would let an oversized file be buffered whole
    /// after both READMEs and <c>docs/TESTING.md</c> said it is not.
    /// </summary>
    private const int PlatformProbeBytes = 4096;

    /// <summary>
    /// The platform the recording already on disk at <paramref name="path"/> names
    /// on its second line, or null when the file is missing, carries no platform
    /// line, or holds neither line inside its first <see cref="PlatformProbeBytes"/>
    /// bytes. That last case is an oversized file: it answers null, the set is not
    /// skipped, and the bounded compare reports the file as a mismatch, which is the
    /// behaviour the bound exists for.
    /// </summary>
    internal static string RecordedPlatform(string path)
    {
        try
        {
            using var file = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read);
            byte[] head = new byte[PlatformProbeBytes];
            int filled = 0;
            while (filled < head.Length)
            {
                int n = file.Read(head, filled, head.Length - filled);
                if (n == 0) break;
                filled += n;
            }
            // The same reader the probe used before, over the bounded head instead of
            // the whole file: BOM detection and ReadLine's line endings both survive,
            // so a recording taken on any host reads the same as it did.
            using var reader = new StreamReader(
                new MemoryStream(head, 0, filled, writable: false), Encoding.UTF8,
                detectEncodingFromByteOrderMarks: true);
            string pin = reader.ReadLine();
            string platform = reader.ReadLine();
            if (pin != null && pin.StartsWith("pin ") && platform != null && platform.StartsWith("platform "))
            {
                return platform.Substring("platform ".Length);
            }
        }
        catch (IOException)
        {
        }
        catch (UnauthorizedAccessException)
        {
        }
        return null;
    }

    // ── The arithmetic path a recording names (Q338) ──────────────────────────

    /// <summary>
    /// The arithmetic path this host records: the pin's OpenMetaverse Vector3 and
    /// Quaternion branch on <c>Sse41.IsSupported</c>, and the recorded bits are of
    /// the branch it answers. <c>IsSupported</c> is false off x86, where the scalar
    /// path is the only one, so a host that answers scalar records the scalar path.
    /// </summary>
    internal static string HostArithmetic()
        => System.Runtime.Intrinsics.X86.Sse41.IsSupported ? "sse41" : "scalar";

    /// <summary>
    /// The arithmetic path the recording already on disk at <paramref name="path"/>
    /// names on its second line, or null when the file is missing, carries no
    /// arithmetic line, or holds neither line inside its first
    /// <see cref="PlatformProbeBytes"/> bytes. The same bounded read
    /// <see cref="RecordedPlatform"/> does, keyed on the arithmetic line: the probe
    /// runs before the compare, on the one file the tool branches on, so the bound
    /// is the bound there too and an oversized file is never buffered whole.
    /// </summary>
    internal static string RecordedArithmetic(string path)
    {
        try
        {
            using var file = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read);
            byte[] head = new byte[PlatformProbeBytes];
            int filled = 0;
            while (filled < head.Length)
            {
                int n = file.Read(head, filled, head.Length - filled);
                if (n == 0) break;
                filled += n;
            }
            using var reader = new StreamReader(
                new MemoryStream(head, 0, filled, writable: false), Encoding.UTF8,
                detectEncodingFromByteOrderMarks: true);
            string pin = reader.ReadLine();
            string arithmetic = reader.ReadLine();
            if (pin != null && pin.StartsWith("pin ") && arithmetic != null && arithmetic.StartsWith("arithmetic "))
            {
                return arithmetic.Substring("arithmetic ".Length);
            }
        }
        catch (IOException)
        {
        }
        catch (UnauthorizedAccessException)
        {
        }
        return null;
    }

    // The twenty-five rotation cases as the float32 bits the pinned Phlox
    // methods return, one recording per arithmetic path (rot-first-bits-sse41.txt
    // and rot-first-bits-scalar.txt), as expr-bits.txt does for the math family.
    // The calls are direct and the instance uninitialized: the bodies at
    // LSLSystemAPI.cs 1389-1478 build their values from the static Vector3
    // and Quaternion operators and from Math/MathF and touch no instance
    // state. The path a recording carries is the host's Sse41.IsSupported
    // answer, which RunRotFirstBits writes into the file's second line.
    //
    // The five-digit said text cannot see any of this. A one-ulp difference in
    // the quaternion square sum, in a normalize that multiplies a reciprocal
    // instead of dividing, or in the sign of a zero component leaves every
    // said line unchanged, so the bits are the only recording that makes the
    // port's normalize decisions checkable on both paths (docs/found/
    // Q338.md). The three llRot2Euler cases whose X angle is -0 also pin
    // that sign: the summed text form turns -0 into +0 and cannot show it.
    //
    // Two cases the review names are here. rot2fwd_pathsplit is the input
    // whose five-digit text the two branches spell differently
    // (<-0.80934, 0.04679, 0.58548> on the SSE4.1 path and
    // <-0.80934, 0.04679, 0.58547> on the scalar one), so it stays out of
    // rot-first.txt, whose text must be path-independent, and is in both bits
    // files. rotbetween_inf_cross
    // is the pair whose cross product overflows to <inf, 0, 0>: the
    // normalize guard passes on the infinite length squared and answers
    // <NaN, 0, 0>, so the NaN-axis branch of llRotBetween (LSLSystemAPI.cs
    // 1470) answers Identity on both paths.
    //
    // No case answers a NaN. .NET's Atan2 and Acos carry the opposite NaN
    // payload sign from glibc's on those inputs (docs/found/Q338.md), both
    // render as "NaN" in every text form either engine has, and a payload bit
    // is therefore not a difference either engine can show; the NaN case stays
    // in rot-first.txt, where the text is the observable.
    private static float[] Xyz(Vector3 v) => new[] { v.X, v.Y, v.Z };

    private static float[] Xyzw(Quaternion q) => new[] { q.X, q.Y, q.Z, q.W };

    private const float Sqrt2Half = 0.7071067811865476f;
    private const float PiHalf = 1.5707963267948966f;

    private static readonly (string Name, Func<Phlox.ScriptEngine.ILSLSystemAPI, float[]> Call)[]
        RotBitCases =
    {
        // The three -0 X angles the summed text hides, and the two other
        // llRot2Euler paths: the zero quaternion that runs the full path, and
        // the m == 0 rotation that answers Vector3.Zero.
        ("rot2euler_zero_quat", api => Xyz(api.llRot2Euler(new Quaternion(0f, 0f, 0f, 0f)))),
        ("rot2euler_identity", api => Xyz(api.llRot2Euler(new Quaternion(0f, 0f, 0f, 1f)))),
        ("rot2euler_z90", api => Xyz(api.llRot2Euler(new Quaternion(0f, 0f, Sqrt2Half, Sqrt2Half)))),
        ("rot2euler_180diag", api => Xyz(api.llRot2Euler(new Quaternion(Sqrt2Half, Sqrt2Half, 0f, 0f)))),
        ("rot2euler_m0", api => Xyz(api.llRot2Euler(new Quaternion(0.5f, 0.5f, 0f, 0f)))),
        ("rot2euler_x90", api => Xyz(api.llRot2Euler(api.llEuler2Rot(new Vector3(PiHalf, 0f, 0f))))),
        // The pitch-sine pole: a 90-degree turn about Y maps <0, 0, 1> onto
        // <1, 0, 0>, so the sine reaches 1 and the clamp to x = 0 runs.
        // Without this case the clamp is dead in every recording.
        ("rot2euler_ypole", api => Xyz(api.llRot2Euler(new Quaternion(0f, Sqrt2Half, 0f, Sqrt2Half)))),
        // The vector normalize: an input quaternion of no unit length, so the
        // length guard, the divide and the left-to-right square sum all run.
        ("rot2fwd_scaled", api => Xyz(api.llRot2Fwd(new Quaternion(0.3f, -0.4f, 0.15f, 0.86f)))),
        // The review's input: the two branches' five-digit texts differ here,
        // so both bits files carry it.
        ("rot2fwd_pathsplit", api => Xyz(api.llRot2Fwd(new Quaternion(0.1f, -0.87f, 0.38f, 0.29f)))),
        ("rot2left_z90", api => Xyz(api.llRot2Left(new Quaternion(0f, 0f, Sqrt2Half, Sqrt2Half)))),
        ("rot2up_identity", api => Xyz(api.llRot2Up(new Quaternion(0f, 0f, 0f, 1f)))),
        // llRotBetween: the magnitude product of two lengths, the clamp and
        // the axis normalize, plus the two early answers.
        ("rotbetween_zero_pair", api => Xyzw(api.llRotBetween(Vector3.Zero, Vector3.Zero))),
        ("rotbetween_parallel", api => Xyzw(api.llRotBetween(new Vector3(1f, 0f, 0f), new Vector3(2f, 0f, 0f)))),
        ("rotbetween_generic", api => Xyzw(api.llRotBetween(new Vector3(1f, 2f, 3f), new Vector3(-0.5f, 0.25f, 2f)))),
        // The cross of <0, 1e30, 0> and <0, 0, 1e30> overflows to <inf, 0,
        // 0>: the guard passes on the infinite length squared, the normalize
        // answers <NaN, 0, 0>, and the NaN-axis branch answers Identity on
        // both paths.
        ("rotbetween_inf_cross", api => Xyzw(api.llRotBetween(new Vector3(0f, 1e30f, 0f), new Vector3(0f, 0f, 1e30f)))),
        // llEuler2Rot ends in Quaternion.Normalize, the one pairwise square
        // sum of the four, on a rotation of no unit length.
        ("euler2rot_z90", api => Xyzw(api.llEuler2Rot(new Vector3(0f, 0f, PiHalf)))),
        ("euler2rot_generic", api => Xyzw(api.llEuler2Rot(new Vector3(0.3f, -1.1f, 2.2f)))),
        // The last four are the two normalizes' orders and their divide, each
        // on an input the search found where the other choice moves a result
        // bit. The first two pair: Quaternion.Normalize's (x²+y²)+(z²+w²)
        // against ((x²+y²)+z²)+w², and its divide against a reciprocal
        // multiply. The last two do the same for Vector3.Normalize's
        // left-to-right sum over the zero fourth lane. Without these the two
        // orders and the two forms agree on every other case here, and a
        // reverted port would still match the recording.
        ("euler2rot_pairwise", api => Xyzw(api.llEuler2Rot(new Vector3(0.12621915340423584f, 0.9259252548217773f, -0.0014971954515203834f)))),
        ("euler2rot_reciprocal", api => Xyzw(api.llEuler2Rot(new Vector3(1.0158886909484863f, 0.7627138495445251f, -2.2605390548706055f)))),
        // llAxes2Rot's three branches and its 0.5f / sqrt form.
        ("axes2rot_scaled", api => Xyzw(api.llAxes2Rot(new Vector3(2f, 0f, 0f), new Vector3(0f, 1f, 0f), new Vector3(0f, 0f, 1f)))),
        ("axes2rot_xbranch", api => Xyzw(api.llAxes2Rot(new Vector3(0.9f, 0f, 0f), new Vector3(0f, -0.5f, 0f), new Vector3(0f, 0f, -0.5f)))),
        // CreateFromAxisAngle through the instance Normalize, and its zero
        // axis, which takes the guard and answers the zero vector.
        ("axisangle_z90", api => Xyzw(api.llAxisAngle2Rot(new Vector3(0f, 0f, 1f), PiHalf))),
        ("axisangle_zero_axis", api => Xyzw(api.llAxisAngle2Rot(Vector3.Zero, PiHalf))),
        ("axisangle_pairwise", api => Xyzw(api.llAxisAngle2Rot(new Vector3(0.8102707266807556f, -1.0263676643371582f, -0.3743351697921753f), PiHalf))),
        ("axisangle_reciprocal", api => Xyzw(api.llAxisAngle2Rot(new Vector3(-3.664957284927368f, 3.8575472831726074f, 3.718062162399292f), PiHalf))),
    };

    /// <summary>
    /// rot-first-bits-<path>.txt: the pin, the arithmetic path and one case name
    /// with the lowercase hex float32 bits of every component, in list order.
    /// No scene is started.
    /// </summary>
    private static string RunRotFirstBits(string revision)
    {
        var api = (Phlox.ScriptEngine.ILSLSystemAPI)RuntimeHelpers.GetUninitializedObject(
            typeof(Phlox.ScriptEngine.LSLSystemAPI));
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "arithmetic " + HostArithmetic());
        foreach (var (name, call) in RotBitCases)
        {
            var words = call(api).Select(bit => BitConverter.SingleToUInt32Bits(bit).ToString("x8"));
            Line(sb, name + " " + string.Join(' ', words));
        }
        return sb.ToString();
    }

    // ── Exact float text (P4.F1.3 onward) ─────────────────────────────────────

    // (string)(float) says six decimals, so an answer one ulp off the pin's
    // reads the same. The float rows' scripts say their answers through these
    // two functions instead: F writes a float as its sign, its 24-bit
    // significand and its power of two ("+10485760p-21" is 5.0), as +0 or -0,
    // as +inf or -inf, or as nan; V writes a vector as three of those. Every
    // step is exact on both engines: halving a value at or above 2 and
    // doubling one below 1 lose no bit, and the significand is an integer
    // below 2^24. The sign of a zero is read with llAtan2(0.0, f), which is pi
    // for -0 and 0 for +0, because a negative zero compares equal to zero.
    private const string ExactText =
        "string F(float f)\n{\n"
        + "    if (f != f) return \"nan\";\n"
        + "    string s = \"+\";\n"
        + "    if (f < 0.0)\n    {\n        s = \"-\";\n        f = -f;\n    }\n"
        + "    else if (f == 0.0)\n    {\n"
        + "        if (llAtan2(0.0, f) > 1.0) s = \"-\";\n"
        + "        return s + \"0\";\n    }\n"
        + "    if (f - f != 0.0) return s + \"inf\";\n"
        + "    integer e = 0;\n"
        + "    while (f >= 2.0)\n    {\n        f = f / 2.0;\n        e = e + 1;\n    }\n"
        + "    while (f < 1.0)\n    {\n        f = f * 2.0;\n        e = e - 1;\n    }\n"
        + "    return s + (string)((integer)(f * 8388608.0)) + \"p\" + (string)(e - 23);\n}\n\n"
        + "string V(vector v)\n{\n"
        + "    return \"<\" + F(v.x) + \",\" + F(v.y) + \",\" + F(v.z) + \">\";\n}\n\n";

    /// <summary>A said-case script: <see cref="ExactText"/>, then one llSay line per case, in list order.</summary>
    private static string ExactScript((string Name, string Expr)[] cases)
    {
        var sb = new StringBuilder(ExactText);
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (var (name, expr) in cases)
        {
            sb.Append("        llSay(0, \"").Append(name).Append(" \" + ").Append(expr).Append(");\n");
        }
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    /// <summary>The case name and expression of every said line, tab separated.</summary>
    private static string CasesText((string Name, string Expr)[] cases)
    {
        var sb = new StringBuilder();
        foreach (var (name, expr) in cases)
        {
            sb.Append(name).Append('\t').Append(expr).Append('\n');
        }
        return sb.ToString();
    }

    // ── The said-case run (P4.F1.2, P4.F1.3 onward) ───────────────────────────

    /// <summary>
    /// One run of a said-case script: rez <paramref name="source"/> in a prim with the pin's ChatModule, pump until
    /// it said <paramref name="count"/> lines and waits, and record every line. <paramref name="what"/> names the
    /// script in the errors.
    /// </summary>
    private static string RunSaidCases(string revision, bool yengine, string what, string source, int count)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        AppendSaidCases(sb, yengine, what, source, count);
        return sb.ToString();
    }

    /// <summary>
    /// The body of one said-case run, appended to <paramref name="sb"/> after whatever the caller has already
    /// written: the engine, the script's SHA-256, every line the script said and the queue it left. A set that
    /// records more than one run in one file (Q345's numeric recording writes its two gate sections beside the
    /// value run) calls this itself under its own <c>section</c> line; <see cref="RunSaidCases"/> is the one-run
    /// form of the same body.
    /// </summary>
    private static void AppendSaidCases(StringBuilder sb, bool yengine, string what, string source, int count)
    {
        using var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());

        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = Source,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;

        UUID item = h.RezScriptInto(part, source);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.SaidOn.Count >= count && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the " + what + " script did not say every case: " + h.Diagnose(item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the " + what + " script is " + h.RunStateOf(item));
        if (h.SaidOn.Count != count)
            throw new InvalidOperationException($"the {what} script said {h.SaidOn.Count} lines, not {count}");

        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
        foreach (var (channel, message) in h.SaidOn)
        {
            if (channel != 0)
                throw new InvalidOperationException("the " + what + " script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "queue " + tap.Queue().Count);
    }

    // ── The lone-surrogate death run and the loader's own view (P4.F2.6) ───────

    // SlConst.cs 77: the error channel ShoutError speaks on.
    private const int DebugChannel = 2147483647;

    /// <summary>
    /// One lone-surrogate script (P4.F2.6). It dies in the JSON call; the
    /// recording holds the marker say, the stopped state, the terminated reason
    /// and the shout TerminateWithError makes
    /// (PhloxExecutionScheduler.cs 3452-3476, LSLSystemAPI.cs 658-662).
    /// </summary>
    private static string RunJsonDies(string revision, bool yengine, string script, UUID asset, UUID rezzedItem)
    {
        using var h = new SchedulerHarness(withYEngine: yengine);
        RequireEngines(h, yengine);
        UUID itemId = h.RezScript(script, asset, rezzedItem);
        if (!h.PumpUntil(() => h.RunStateOf(itemId) == "Killed", Cap))
            throw new InvalidOperationException(
                "the lone-surrogate script did not die: " + h.Diagnose(itemId) + DiagnoseLoader(h.Loader, itemId));
        h.PumpFor(TimeSpan.FromMilliseconds(200));
        if (h.RunStateOf(itemId) != "Killed")
            throw new InvalidOperationException("the lone-surrogate script woke: " + h.RunStateOf(itemId));
        string status = h.StatusOf(itemId);
        int at = status.IndexOf("terminated=", StringComparison.Ordinal);
        if (at < 0) throw new InvalidOperationException("the status has no terminated reason: " + status);
        string reason = status.Substring(at + "terminated=".Length);
        if (reason == "-") throw new InvalidOperationException("the script died without a reason");
        var markers = h.SaidOn.Where(s => s.Channel != DebugChannel).ToArray();
        var errors = h.SaidOn.Where(s => s.Channel == DebugChannel).ToArray();
        if (errors.Length != 1)
            throw new InvalidOperationException("expected one error shout, found " + errors.Length);
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        Line(sb, "asset " + asset);
        Line(sb, "item " + itemId);
        foreach (var (_, message) in markers) Line(sb, "say " + Hex(Encoding.UTF8.GetBytes(message)));
        Line(sb, "state Killed");
        Line(sb, "terminated " + reason);
        Line(sb, "error " + Hex(Encoding.UTF8.GetBytes(errors[0].Message)));
        return sb.ToString();
    }

    /// <summary>Whether the script left its first event: waiting, or stopped for good.</summary>
    private static bool Settled(SchedulerHarness h, UUID item)
    {
        string state = h.RunStateOf(item);
        return state == "Waiting" || state == "Killed";
    }

    /// <summary>
    /// The loader's own view of one item, past what the harness's Diagnose shows: whether a load
    /// was posted for it, where its compile job sits, and the compile outcome the editor would get
    /// (WaitForCompileErrors answers null when Phlox has no load of the item). Read-only reflection
    /// over the pin's internals.
    /// </summary>
    private static string DiagnoseLoader(object loader, UUID item)
    {
        var type = loader.GetType();
        const BindingFlags flags = BindingFlags.NonPublic | BindingFlags.Instance;
        var sb = new StringBuilder(" loader:");
        var latest = type.GetField("m_LatestSerial", flags)?.GetValue(loader) as System.Collections.IDictionary;
        sb.Append($" posted={(latest is not null && latest.Contains(item))}");
        sb.Append($" compilesOutstanding={type.GetField("m_CompilesOutstanding", flags)?.GetValue(loader)}");
        sb.Append($" inFlight={(type.GetField("m_InFlight", flags)?.GetValue(loader) as ICollection)?.Count ?? -1}");
        sb.Append($" deferredByPrim={(type.GetField("m_DeferredByPrim", flags)?.GetValue(loader) as ICollection)?.Count ?? -1}");
        var wfce = type.GetMethod("WaitForCompileErrors", flags);
        object? outcome = wfce?.Invoke(loader, new object[] { item, TimeSpan.FromSeconds(3) });
        sb.Append(outcome is null
            ? " outcome=null"
            : outcome is System.Collections.Generic.List<string> errors
                ? $" outcome=[{string.Join("; ", errors)}]"
                : $" outcome={outcome}");
        return sb.ToString();
    }

    private sealed class Ref<T> { public T Value; }
}
