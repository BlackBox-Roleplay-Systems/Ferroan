// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Recording the sets side by side (Q853).
//
// A complete `generate` or `verify` used to record every set in one process one
// after another, and most of the run was waiting: a set builds a harness, pumps
// the engine's DoWork by hand and waits for the pump, so the process held well
// under a tenth of one core while the sets took turns. The parent here starts
// several children instead, each of which records a share of the sets, and the
// parent keeps everything that decides the run: which sets there are, which of
// them this host keeps rather than re-records, the digests, the check for a file
// no set writes, and the one verdict.
//
// Children and not threads, because the sets share the pin's process-wide
// statics — the culture and the time zone, `YEngineProcessState`'s gate over
// YEngine's compiler statics, the assembly caches — and because a set that hangs
// would then take the whole run with it. Every child the parent starts is stopped
// on every path out of the run, including the path where starting a later child
// failed, so none is left recording a set, writing staging files or holding the
// host lock after the run has answered. Each child has a folder of its own under
// the run root for what a set puts beside its recording; its working directory is
// the assembly folder, because the pin loads its service assemblies by bare dll
// name from there (`SceneHelpers.cs` 102 and 220), so the saved-state database
// every engine opens (`PhloxEngine.cs` 266 and 437, resolved against the working
// directory) is one file for the whole run and not one per child.
//
// The work queue is folders under the run root and a claim is a rename: a child
// moves `pending/<n>-<set>` to `claimed/<n>-<set>`, and only the child whose
// rename won records that set. That is why the shares end together without any
// set's time being known in advance — a child takes the next set when it is
// free, so a slow set delays only the child holding it, where a partition cut
// before the run would make every child wait for its own longest share. A static
// longest-first order would need every set's time before the run, and nothing
// measures a set's time except running it; what each child does measure is
// printed here as the run's own summary, and it is that measurement a second run
// of the same sets is compared against.
//
// The host lock of Q840 needs no change here, and the per-set bound does not
// reach into it. A set that uses something of which the host has only one answers
// `RecordingSet.NeedsHostLock` and holds the one whole-host lock for the whole of
// its own Record, so between children of one run and between runs of several
// lanes those sets keep taking turns; every other set runs side by side, which is
// what Q840 already said. The two sets that answer it are one set each, so no two
// children of one run reach the fixed ports at the same instant, and
// `linkinventory`'s bytecode folder now sits in the child's own folder under the
// run root rather than in a name every run on the host shares. The bytecode run
// root `SchedulerHarness` already keys on the process id, and each child is its
// own. A child waiting for that lock keeps its busy file fresh, because the wait
// is bounded by `FERROAN_SCRIPT_ORACLE_LOCK_TIMEOUT` — 1800 s by default, above
// the per-set bound's 900 s — and answers the contention code when it runs out; a
// child stopped in the middle of it would be recorded as an error and the run
// would answer 1 naming the bound instead of 3 naming the host.
//
// One thing is neither per child nor one-of-a-kind: the saved-state database,
// which every engine opens under the working directory the child runs in, and
// which is therefore the run's one file — as it is one file for the three regions
// of a real server, which the pin's state manager answers with WAL, a 5 s busy
// timeout on every connection and one writer per process (`StateManager.cs`
// 91-102). No set reads a row another set wrote, so sharing the file costs the
// run its turns at the writer lock and nothing else. The one set that removed the
// file between its own sections, `linkinventory`, moves the database into a folder
// of its own instead (`Sets/OsslLinkInventory.cs`), so no run removes a file
// from under a child that is still recording.

using System.Diagnostics;
using System.Globalization;

namespace Ferroan.ScriptOracle;

/// <summary>
/// The folders of one run under its run root, and the claim that hands a set to
/// one child. Every operation is a rename of one file, so two children asking
/// for the same set leave one of them holding it and the other moving on.
/// </summary>
internal static class WorkQueue
{
    /// <summary>The folders, each named for what its files are.</summary>
    public const string Pending = "pending";
    public const string Claimed = "claimed";
    public const string Done = "done";
    public const string Failed = "failed";
    public const string Busy = "busy";
    public const string Staging = "staging";
    public const string Timing = "timing";
    public const string Work = "work";

    /// <summary>
    /// The run's folders, in the order they are made. Every one of them is a queue
    /// folder but `work`, which holds each child's own folder.
    /// </summary>
    private static readonly string[] Folders = { Pending, Claimed, Done, Failed, Busy, Staging, Timing, Work };

    /// <summary>How wide the ordinal in front of a set name is, so the queue sorts into the run's order.</summary>
    private const int IndexWidth = 4;

    public static string Folder(string runRoot, string name) => Path.Combine(runRoot, name);

    /// <summary>The queue file's name for one set at its ordinal: `<n>-<set>`.</summary>
    public static string Entry(int index, string stem) =>
        index.ToString("D" + IndexWidth, CultureInfo.InvariantCulture) + "-" + stem;

    /// <summary>The set a queue file's name carries.</summary>
    public static string StemOf(string entry)
    {
        int dash = entry.IndexOf('-');
        return dash >= 0 && dash + 1 < entry.Length
            ? entry[(dash + 1)..]
            : throw new InvalidOperationException($"'{entry}' is not a queue entry");
    }

    /// <summary>
    /// Prepares the run root's folders and fills the queue with the sets to
    /// record, in the order the run lists them. Returns the queue file name of
    /// each set in that same order, so the parent can find what it asked for.
    /// </summary>
    public static List<string> Prepare(string runRoot, IReadOnlyList<RecordingSet> todo)
    {
        foreach (string name in Folders) Directory.CreateDirectory(Folder(runRoot, name));
        var entries = new List<string>(todo.Count);
        for (int i = 0; i < todo.Count; i++)
        {
            string entry = Entry(i, todo[i].Name);
            entries.Add(entry);
            File.WriteAllBytes(Path.Combine(Folder(runRoot, Pending), entry), Array.Empty<byte>());
        }
        return entries;
    }

    /// <summary>
    /// Takes the next set for one child, by renaming its queue file out of
    /// `pending`. Null when the queue holds none: every set is claimed, or the
    /// ones left belong to a child that is still recording them.
    /// </summary>
    public static string? Claim(string runRoot, int child)
    {
        string[] pending;
        try
        {
            pending = Directory.GetFiles(Folder(runRoot, Pending));
        }
        catch (DirectoryNotFoundException)
        {
            return null;
        }
        catch (IOException)
        {
            return null;
        }
        Array.Sort(pending, (a, b) => string.CompareOrdinal(Path.GetFileName(a), Path.GetFileName(b)));
        foreach (string source in pending)
        {
            string name = Path.GetFileName(source);
            try
            {
                // overwrite: false, so a second child asking for the same set is
                // refused by the operating system and moves on to the next one.
                File.Move(source, Path.Combine(Folder(runRoot, Claimed), name));
            }
            catch (IOException)
            {
                continue;
            }
            catch (UnauthorizedAccessException)
            {
                continue;
            }
            File.WriteAllText(Path.Combine(Folder(runRoot, Busy), child.ToString(CultureInfo.InvariantCulture)), name);
            return name;
        }
        return null;
    }

    /// <summary>Says a set is recorded, and stops marking the child busy with it.</summary>
    public static void Recorded(string runRoot, int child, string entry)
    {
        TryDelete(Path.Combine(Folder(runRoot, Busy), child.ToString(CultureInfo.InvariantCulture)));
        File.Move(Path.Combine(Folder(runRoot, Claimed), entry), Path.Combine(Folder(runRoot, Done), entry));
    }

    /// <summary>
    /// Says a set stopped, with the kind the parent's exit code turns on:
    /// `contention` when the stop was Q840's whole-host lock or a fixed port, and
    /// `error` for anything else. False when the set was recorded after all — the
    /// bound fired at the same instant the child finished it, and the recording
    /// wins.
    /// </summary>
    public static bool Fail(string runRoot, int child, string entry, string kind, string problem)
    {
        if (Exists(Path.Combine(Folder(runRoot, Done), entry))) return false;
        TryDelete(Path.Combine(Folder(runRoot, Busy), child.ToString(CultureInfo.InvariantCulture)));
        try
        {
            string source = Path.Combine(Folder(runRoot, Claimed), entry);
            string target = Path.Combine(Folder(runRoot, Failed), entry);
            if (File.Exists(source)) File.Move(source, target);
            File.WriteAllText(target, kind + "\n" + problem + "\n");
            return true;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            Console.Error.WriteLine($"script oracle: could not record that the set {StemOf(entry)} stopped: {e.Message}");
            return true;
        }
    }

    /// <summary>The child's measured time for one set, in the run's own summary.</summary>
    public static void Time(string runRoot, string entry, string text) =>
        TryWrite(Path.Combine(Folder(runRoot, Timing), entry), text);

    /// <summary>How many queue files sit in one folder.</summary>
    public static int Count(string runRoot, string folder)
    {
        try
        {
            return Directory.EnumerateFiles(Folder(runRoot, folder)).Count();
        }
        catch (Exception e) when (e is DirectoryNotFoundException or IOException or UnauthorizedAccessException)
        {
            return 0;
        }
    }

    /// <summary>Every queue entry the run has answered for, in `done` or in `failed`.</summary>
    public static List<string> Answered(string runRoot)
    {
        var answered = new List<string>();
        foreach (string folder in new[] { Done, Failed }) answered.AddRange(Entries(runRoot, folder));
        answered.Sort(StringComparer.Ordinal);
        return answered;
    }

    /// <summary>The queue entries of one folder, in the run's order.</summary>
    public static List<string> Entries(string runRoot, string folder)
    {
        string[] paths;
        try
        {
            paths = Directory.GetFiles(Folder(runRoot, folder));
        }
        catch (Exception e) when (e is DirectoryNotFoundException or IOException or UnauthorizedAccessException)
        {
            return new List<string>();
        }
        var names = paths.Select(Path.GetFileName).Where(n => n != null).Select(n => n!).ToList();
        names.Sort(StringComparer.Ordinal);
        return names;
    }

    /// <summary>Whether one file exists, treating an unreadable path as no.</summary>
    public static bool Exists(string path)
    {
        try
        {
            return File.Exists(path);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            return false;
        }
    }

    /// <summary>
    /// One child's own folder under the run root. It is not the child's working
    /// directory — that is the assembly folder, because the pin loads its service
    /// assemblies by bare dll name from there — but the folder a set of this child
    /// puts what no other process on the host may share in, and it goes with the run.
    /// </summary>
    public static string ChildWork(string runRoot, int child) =>
        Path.Combine(Folder(runRoot, Work), "child-" + child.ToString(CultureInfo.InvariantCulture));

    /// <summary>Where one set's recorded files are staged, ready for the parent to read.</summary>
    public static string Staged(string runRoot, string stem) => Path.Combine(Folder(runRoot, Staging), stem);

    public static void TryDeleteBusy(string runRoot, int child) =>
        TryDelete(Path.Combine(Folder(runRoot, Busy), child.ToString(CultureInfo.InvariantCulture)));

    /// <summary>
    /// Keeps one set's clock fresh, by touching the busy file the parent reads the
    /// per-set bound against. The bound is a wall clock from the claim, and a set
    /// that needs the host waits for Q840's whole-host lock before its `Record`
    /// starts: that wait is bounded by `FERROAN_SCRIPT_ORACLE_LOCK_TIMEOUT`
    /// (1800 s by default, above this bound's 900 s) and answers
    /// <see cref="HostLock.ContentionExitCode"/>, so the bound must not count it.
    /// A child stopped while it waited would be recorded as an `error` and the run
    /// would answer 1 naming the bound, instead of waiting the lock out and
    /// answering the contention code the runner names specially. The child calls
    /// this once before each retry of the lock wait, and once more when the lock
    /// is its own, so the bound measures the set's recording and not the wait.
    /// </summary>
    public static void TouchBusy(string runRoot, int child, string entry)
    {
        try
        {
            string path = Path.Combine(Folder(runRoot, Busy), child.ToString(CultureInfo.InvariantCulture));
            if (File.Exists(path)) File.SetLastWriteTimeUtc(path, DateTime.UtcNow);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            Console.Error.WriteLine($"script oracle: could not restart the bound of the set {StemOf(entry)}: {e.Message}");
        }
    }

    private static void TryDelete(string path)
    {
        try
        {
            File.Delete(path);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
        }
    }

    private static void TryWrite(string path, string text)
    {
        try
        {
            File.WriteAllText(path, text);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
        }
    }

    /// <summary>
    /// Removes one run's folders. Best effort, and only for a run that went
    /// through: a run that stopped keeps its evidence, and says where it is.
    /// </summary>
    public static void RemoveTree(string root)
    {
        try
        {
            if (!Directory.Exists(root)) return;
            foreach (string file in Directory.EnumerateFiles(root, "*", SearchOption.AllDirectories)) TryDelete(file);
            foreach (string dir in Directory.EnumerateDirectories(root, "*", SearchOption.AllDirectories)
                         .OrderByDescending(d => d.Length))
                try { Directory.Delete(dir); } catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
            Directory.Delete(root);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            Console.Error.WriteLine($"script oracle: could not remove the run folder {root}: {e.Message}");
        }
    }
}

/// <summary>
/// One child the parent started: its process, its ordinal, the most memory it was
/// seen to hold, and whether the parent has accounted for it. A child the parent
/// stops is stopped through its own process object and not through a name matched
/// against the host, so no other lane's process can be caught by it.
/// </summary>
internal sealed class ChildProcess
{
    public required Process Process { get; init; }
    public required int Index { get; init; }

    /// <summary>Its process id, kept because the handle is disposed when the child is accounted for.</summary>
    public required int Pid { get; init; }

    /// <summary>The most memory this child was seen to hold, in bytes.</summary>
    public long PeakBytes { get; set; }

    /// <summary>Its exit code, once it has ended and the parent has read it.</summary>
    public int? ExitCode { get; set; }

    /// <summary>Whether the parent has stopped it and read what it left behind.</summary>
    public bool Reaped { get; private set; }

    /// <summary>
    /// Why the parent ended this child while it was still running, or null when the
    /// child ended itself. The queue records what a *set* did and never how a child
    /// ended, so this is the only account of a stop that a child's own exit code
    /// would not give: <see cref="ParentRun.Gather"/> answers for every child from
    /// it (Q853's review: a child stopped after the shutdown grace answered nothing
    /// at all and the run still took its verdict from the set markers).
    /// </summary>
    public string? StoppedWhile { get; private set; }

    /// <summary>
    /// Whether the queue already carries a failure that names this child's stop, so
    /// <see cref="ParentRun.Gather"/> does not report the same stop twice. Set only
    /// where the parent stopped a child for a reason it recorded against a set.
    /// </summary>
    public bool StopNamed { get; set; }

    /// <summary>Whether the child is still running.</summary>
    public bool Running => !Reaped && !Process.HasExited;

    /// <summary>Stops the child and whatever it started itself, once, and disposes the handle.</summary>
    public void Stop(string? why)
    {
        if (Reaped) return;
        Reaped = true;
        try
        {
            if (!Process.HasExited)
            {
                // Recorded before the kill: a child the parent ends has an exit the
                // run owes an account of, and `Gather` reads this afterwards.
                StoppedWhile = why;
                Process.Kill(entireProcessTree: true);
            }
            Process.WaitForExit(5000);
            // A child that had already ended on its own has an exit code the run owes
            // an account of, and this is the last hold on the handle: a disposed
            // process gives no code, and `Gather` answers for every child from one.
            if (Process.HasExited) ExitCode ??= Process.ExitCode;
        }
        catch (Exception e) when (e is InvalidOperationException or System.ComponentModel.Win32Exception)
        {
            Console.Error.WriteLine($"script oracle: child {Index} (pid {Pid}) could not be stopped ({why}): {e.Message}");
        }
        finally
        {
            try { Process.Dispose(); } catch (ObjectDisposedException) { }
        }
    }

    /// <summary>
    /// The most memory this child has held, in bytes, or zero where nothing on
    /// this host reports it. The parent samples it every poll and keeps the most,
    /// so a platform whose only answer is a current size still ends at a peak.
    /// </summary>
    public long WorkingSet()
    {
        long fromKernel = PeakFromKernel();
        if (fromKernel != 0) return fromKernel;
        try
        {
            return Process.WorkingSet64;
        }
        catch (Exception e) when (e is PlatformNotSupportedException or InvalidOperationException or ObjectDisposedException)
        {
            return 0;
        }
    }

    /// <summary>
    /// The child's own peak from the kernel's account of it, or zero where there
    /// is no procfs to read.
    ///
    /// .NET's <see cref="Process.WorkingSet64"/> is not that number on this host,
    /// which Q853 measured twice against the two outside readings: two children
    /// recording `region-say-owner-say` and `agent-data` stood at 155 MiB and
    /// 165 MiB by `ps` while the parent's samples of the property never rose past
    /// 8 MiB, and a complete run whose `simulator` child held 383 MiB for
    /// 368.7 s reported the same 8 MiB. So `VmHWM`, the peak the kernel recorded
    /// for the process, is read where it exists and `VmRSS` behind it for a
    /// kernel with no peak; the property is what is left where neither is — a
    /// host without a procfs, where the read fails and the fallback answers.
    /// </summary>
    private long PeakFromKernel()
    {
        long resident = 0;
        try
        {
            string status = "/proc/" + Pid.ToString(CultureInfo.InvariantCulture) + "/status";
            foreach (string line in File.ReadLines(status))
            {
                if (line.StartsWith("VmHWM:", StringComparison.Ordinal))
                {
                    long peak = Kibibytes(line);
                    if (peak != 0) return peak;
                }
                else if (line.StartsWith("VmRSS:", StringComparison.Ordinal))
                {
                    resident = Kibibytes(line);
                }
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
        }
        return resident;
    }

    /// <summary>The kibibyte figure a `<c>Vm…:</c>` line of a process's status carries, in bytes.</summary>
    private static long Kibibytes(string line)
    {
        string[] words = line.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        return words.Length >= 2
            && long.TryParse(words[1], NumberStyles.Integer, CultureInfo.InvariantCulture, out long kibibytes)
                ? kibibytes * 1024L
                : 0L;
    }
}

/// <summary>The parent's half: hand the sets to children, watch them, and collect what they staged.</summary>
internal static class ParentRun
{
    /// <summary>How often the parent looks at the queue, the children and the bounds.</summary>
    private const int PollMilliseconds = 250;

    /// <summary>How long a child that has answered for every set is given to end itself.</summary>
    private static readonly TimeSpan DrainGrace = TimeSpan.FromSeconds(60);

    /// <summary>
    /// Empties the one saved-state database a run shares, before the first child is
    /// started. The pin's Phlox engine keeps every script's saved state in a SQLite
    /// file under `[InWorldz.Phlox] ScriptEnginesPath`, defaulting to
    /// `ScriptEngines/Phlox/state/script_state.db` against the working directory
    /// (`PhloxEngine.cs` 153, 266, 368-374, 2356) — the assembly folder, for the
    /// reason `Program.Main` gives — so the file outlives the run that wrote it, and
    /// a row is keyed by the item id and the asset id (`StateManager.cs` 494).
    ///
    /// A set that rez's under ids of its own therefore finds the row its previous run
    /// wrote and the engine restores that script where it stopped, instead of
    /// starting it at `state_entry`. Measured: `teleport-throttle` recorded in 24.3 s
    /// and matched its committed file with the database moved aside, and the run
    /// after it — holding the row the first one wrote — answered 1 of the 9
    /// teleports its section requires; three further runs of the set failed the same
    /// way, two of them never reaching its `done` say at all with the script
    /// `Waiting`. A run that fails saves the state it failed with, so the file
    /// poisons the run after it and then the one after that.
    ///
    /// Clearing it is the repair and a folder per child is not: every harness builds
    /// its own config (`SchedulerHarness.cs` 72-79) and the engine reads the key at
    /// Initialise, so a folder per child means a `configure` hook on every harness of
    /// every set. What one file still costs inside a run is its turns at the writer
    /// lock, which the pin answers with WAL and a 5 s busy timeout (`StateManager.cs`
    /// 91-103); what it must never see is a second run's writes, so two runs must not
    /// share one app folder at once.
    /// </summary>
    private static void ClearSharedScriptState()
    {
        string folder = Path.Combine(AppContext.BaseDirectory, "ScriptEngines", "Phlox", "state");
        // The main file and the two a WAL connection leaves beside it: a stale -wal
        // or -shm is recovered into whatever database opens next, and would bring the
        // rows back through the door this method closes.
        foreach (string name in new[] { "script_state.db", "script_state.db-wal", "script_state.db-shm" })
        {
            string path = Path.Combine(folder, name);
            if (File.Exists(path)) File.Delete(path);
        }
    }

    /// <summary>
    /// Records the sets through children and returns what the verdict needs.
    /// <see cref="Collected.ExitCode"/> is zero when the parent goes on to the
    /// verdict, and otherwise the code the tool answers with; nothing is written
    /// for a run that stopped.
    /// </summary>
    public static Collected Collect(RunPlan plan)
    {
        var result = new Collected();
        // Before a child is started and before anything opens the database: a run
        // records from no saved state at all, so what a previous run left behind
        // cannot reach it (ClearSharedScriptState).
        ClearSharedScriptState();
        List<RecordingSet> all;
        try
        {
            all = RecordingSet.Discover();
        }
        catch (HostContentionException e)
        {
            Console.Error.WriteLine("script oracle: " + e.Message);
            result.ExitCode = HostLock.ContentionExitCode;
            return result;
        }
        catch (Exception e)
        {
            Console.Error.WriteLine("script oracle: " + e);
            result.ExitCode = 1;
            return result;
        }

        result.All = all;
        List<RecordingSet> selected;
        try
        {
            selected = Select(plan, all, result);
        }
        catch (Exception e)
        {
            Console.Error.WriteLine("script oracle: " + e.Message);
            result.ExitCode = 2;
            return result;
        }
        result.Selected = selected;

        // Which sets this host keeps rather than re-records is decided here,
        // before a child is started: a child that recorded one would stage files
        // the verdict never reads.
        var todo = new List<RecordingSet>();
        foreach (RecordingSet set in selected)
        {
            string keptBecause = KeptBecause(plan, set);
            if (keptBecause == null)
            {
                todo.Add(set);
                continue;
            }
            Console.WriteLine(plan.Action == "generate"
                ? $"script oracle: {set.Name}.txt was {keptBecause} — keeping the committed file"
                : $"script oracle: {set.Name}.txt was {keptBecause} — skipping the bits comparison");
            result.Kept.Add(set.Name + ".txt");
            result.Kept.Add(set.Name + ".sha256");
            foreach (var (name, _) in set.Inputs) result.Kept.Add(name);
        }

        if (todo.Count == 0)
        {
            Console.WriteLine($"script oracle: {plan.Action} of {plan.Directory} has {selected.Count} recording set(s) to take and none to record on this host");
            return result;
        }

        int children = Math.Min(plan.Children, todo.Count);
        string runRoot = CreateRunRoot();
        result.RunRoot = runRoot;
        // Declared out here and not inside the try, because `Start` adds a child
        // to it the instant that child is running: a child `Start` already started
        // is still reachable when `Start` throws at a later one, and the finally
        // below stops it. Left to itself such a child would go on recording its
        // set, writing staging files the verdict never reads and holding Q840's
        // whole-host lock, after the run had already answered and this process
        // was on its way out.
        var started = new List<ChildProcess>(children);
        var phase = Stopwatch.StartNew();
        try
        {
            result.EntryOf = WorkQueue.Prepare(runRoot, todo);
            Start(plan, runRoot, children, started);
            Watch(plan, runRoot, started, todo.Count);
            phase.Stop();
            result.ExitCode = Gather(runRoot, todo, result, started, phase.Elapsed);
            return result;
        }
        catch (HostContentionException e)
        {
            Console.Error.WriteLine("script oracle: " + e.Message);
            result.ExitCode = HostLock.ContentionExitCode;
            return result;
        }
        catch (Exception e)
        {
            Console.Error.WriteLine("script oracle: " + e);
            result.ExitCode = 1;
            return result;
        }
        finally
        {
            // Every child this run started is stopped on every path out of the
            // try, and before the run folder is touched. `Stop` does nothing for
            // a child `Watch` has already reaped, so the run that went all the
            // way through pays nothing for it.
            foreach (ChildProcess child in started)
            {
                if (child.Running)
                    Console.Error.WriteLine(
                        $"script oracle: child {child.Index} (pid {child.Pid}) was still running when the run stopped and is stopped");
                child.Stop("the run stopped");
            }
            if (result.ExitCode == 0) WorkQueue.RemoveTree(runRoot);
            else Console.WriteLine($"script oracle: the run folder {runRoot} is kept, because the run stopped");
        }
    }

    /// <summary>The sets this run takes: every one, or the ones `--only` names.</summary>
    private static List<RecordingSet> Select(RunPlan plan, List<RecordingSet> all, Collected result)
    {
        if (plan.Only is null) return all;
        var wanted = new HashSet<string>(plan.Only, StringComparer.Ordinal);
        var selected = new List<RecordingSet>();
        foreach (RecordingSet set in all)
            if (wanted.Contains(set.Name))
                selected.Add(set);
        var taken = new HashSet<string>(selected.Select(s => s.Name), StringComparer.Ordinal);
        string[] unknown = wanted.Where(n => !taken.Contains(n)).OrderBy(n => n, StringComparer.Ordinal).ToArray();
        if (unknown.Length != 0)
            throw new UsageProblem(
                $"--only names {unknown.Length} set(s) no recording set carries: {string.Join(", ", unknown)}");
        Console.WriteLine(
            $"script oracle: this run takes {selected.Count} of {all.Count} recording sets (--only {string.Join(",", plan.Only)}). "
            + "A part of a run, and no evidence for a whole run: the files of the sets it did not take are left exactly as they are.");
        result.Partial = true;
        return selected;
    }

    /// <summary>
    /// Why this host keeps the set's committed pair rather than re-recording it,
    /// or null when it re-records. A recording that names its platform or the
    /// arithmetic path it was taken on belongs to that host.
    /// </summary>
    private static string? KeptBecause(RunPlan plan, RecordingSet set)
    {
        string recorded = set.PlatformRecorded
            ? Program.RecordedPlatform(Path.Combine(plan.Directory, set.Name + ".txt")) ?? ""
            : "";
        string recordedArithmetic = set.ArithmeticRecorded
            ? Program.RecordedArithmetic(Path.Combine(plan.Directory, set.Name + ".txt")) ?? ""
            : "";
        return recorded.Length != 0 && recorded != Program.HostPlatform()
            ? $"recorded on {recorded}; this host is {Program.HostPlatform()}"
            : recordedArithmetic.Length != 0 && recordedArithmetic != Program.HostArithmetic()
                ? $"recorded on the {recordedArithmetic} path; this host answers {Program.HostArithmetic()}"
                : null;
    }

    /// <summary>One run's folders under the host's temp directory, named for the parent that made them.</summary>
    private static string CreateRunRoot()
    {
        string root = Path.Combine(Path.GetTempPath(),
            "ferroan-script-oracle-" + Environment.ProcessId.ToString(CultureInfo.InvariantCulture)
            + "-" + Guid.NewGuid().ToString("N")[..8]);
        Directory.CreateDirectory(root);
        return root;
    }

    /// <summary>
    /// Starts the children, each the tool itself with `--child` and the run root,
    /// and adds each one to <paramref name="started"/> the moment it is running.
    /// The list is the caller's so that a child already started is still reachable
    /// when this throws at a later one; the caller stops what is in it.
    /// </summary>
    private static void Start(RunPlan plan, string runRoot, int children, List<ChildProcess> started)
    {
        string executable = Environment.ProcessPath ?? "dotnet";
        string assembly = typeof(ParentRun).Assembly.Location;
        // Started as `dotnet <dll>`, the child is `dotnet <dll> --child ...`;
        // started as the app host, it is the app host with the same arguments and
        // no dll in front of them. The app host's own name is the assembly's name
        // without its `.dll`, and this assembly is called `InWorldz.Phlox.Tests`,
        // whose last dot is not an extension: comparing the two names with their
        // extensions taken off compared `InWorldz.Phlox` with `InWorldz.Phlox.Tests`
        // and started the app host with the dll in front of its arguments, which
        // the tool read as a fifth positional and refused (Q853's first probe).
        // An assembly with no file of its own is a single-file app, whose host is
        // the executable itself.
        bool appHost = assembly.Length == 0
            || string.Equals(executable, Path.ChangeExtension(assembly, null), StringComparison.Ordinal)
            || string.Equals(executable, Path.ChangeExtension(assembly, ".exe"), StringComparison.Ordinal);
        for (int index = 0; index < children; index++)
        {
            var arguments = new List<string>();
            if (!appHost) arguments.Add(assembly);
            arguments.Add(plan.Action);
            arguments.Add(plan.Directory);
            arguments.Add("--revision");
            arguments.Add(plan.Revision);
            if (plan.Yengine) arguments.Add("--yengine");
            arguments.Add("--child");
            arguments.Add(index.ToString(CultureInfo.InvariantCulture));
            arguments.Add("--run-root");
            arguments.Add(runRoot);
            string work = WorkQueue.ChildWork(runRoot, index);
            Directory.CreateDirectory(work);
            var process = new Process
            {
                StartInfo = new ProcessStartInfo
                {
                    FileName = executable,
                    UseShellExecute = false,
                    // The assembly folder, and not the child's own folder under the
                    // run root: the pin's SceneHelpers loads its service assemblies
                    // by bare dll name (`SceneHelpers.cs` 102 and 220, through
                    // ServerUtils.LoadPlugin's Assembly.LoadFrom, 240), and a bare
                    // name is resolved against the working directory. Measured in
                    // Q853's first probe: a child in a folder of its own got no
                    // inventory service and the scene would not build ("Unable to
                    // proceed. Please make sure your ini files in config-include are
                    // updated according to .example's"); in this folder it recorded
                    // linkinventory in 3.5 s. The child sets the same directory
                    // itself (Program.Main), so this is not the only thing keeping
                    // it there; the run's one saved-state database under it is what
                    // `Sets/OsslLinkInventory.cs` gives a folder of its own.
                    WorkingDirectory = AppContext.BaseDirectory,
                    // The children write where the parent writes: one log for the
                    // run, and a stopped child's own last lines are the first
                    // thing its stop leaves behind.
                    RedirectStandardOutput = false,
                    RedirectStandardError = false,
                },
            };
            // `ArgumentList` is a collection with no range add, and it escapes
            // the shell entirely: a set name or a path with a space in it stays
            // one argument.
            foreach (string argument in arguments) process.StartInfo.ArgumentList.Add(argument);
            try
            {
                process.Start();
            }
            catch (Exception e)
            {
                Console.Error.WriteLine($"script oracle: child {index} of {children} could not be started: {e.Message}");
                throw;
            }
            Console.WriteLine($"script oracle: child {index} started as pid {process.Id}, its own folder {work}");
            // Added to the caller's list the moment it is running and before
            // anything that can throw follows, so a later child's failure leaves
            // this one stoppable by the caller's finally.
            started.Add(new ChildProcess { Process = process, Index = index, Pid = process.Id });
        }
    }

    /// <summary>
    /// Watches the children until every set is answered for or none is left to
    /// answer it: the per-set bound, a child that ended, and the memory each one
    /// was seen to hold.
    /// </summary>
    private static void Watch(RunPlan plan, string runRoot, List<ChildProcess> started, int todo)
    {
        while (true)
        {
            foreach (ChildProcess child in started)
            {
                if (!child.Running) continue;
                long working = child.WorkingSet();
                if (working > child.PeakBytes) child.PeakBytes = working;
            }

            // A set past its bound: name it, stop the child holding it, and let
            // the others finish. The bound is generous — a set that has not
            // finished in this long is hung, not slow — and the message names the
            // set, the bound and where the bound comes from. It reads the busy
            // file's last write, which a child waiting for Q840's whole-host lock
            // keeps fresh, so that wait is counted against the lock's own bound
            // and its own answer and not against this one (WorkQueue.TouchBusy).
            foreach (string busy in WorkQueue.Entries(runRoot, WorkQueue.Busy))
            {
                string path = Path.Combine(WorkQueue.Folder(runRoot, WorkQueue.Busy), busy);
                int childIndex;
                string entry;
                double age;
                try
                {
                    childIndex = int.Parse(Path.GetFileNameWithoutExtension(busy), CultureInfo.InvariantCulture);
                    entry = File.ReadAllText(path).Trim();
                    age = (DateTime.UtcNow - File.GetLastWriteTimeUtc(path)).TotalSeconds;
                }
                catch (Exception e) when (e is IOException or UnauthorizedAccessException or FormatException)
                {
                    continue;
                }
                if (age <= plan.SetSeconds) continue;
                ChildProcess? holder = started.FirstOrDefault(c => c.Index == childIndex && c.Running);
                if (holder is null) continue;
                // The claim is read again immediately before anything is done on
                // account of it, and the worker is stopped only while the same claim
                // is still the one on disk and still overdue. Two separate reads of
                // one claim left a window as wide as the poll: a child that
                // completed the set inside it had already removed the busy file
                // (WorkQueue.Recorded), the second read of the missing file was not
                // an age at all, and the worker was stopped for a set it had just
                // recorded, leaving its next set unclaimed and unrecorded (Q853's
                // review). `Fail` answers false for the same reason — the recording
                // wins — and the stop follows that answer and not the first read.
                string? still;
                try
                {
                    still = File.ReadAllText(path).Trim();
                    age = (DateTime.UtcNow - File.GetLastWriteTimeUtc(path)).TotalSeconds;
                }
                catch (Exception e) when (e is IOException or UnauthorizedAccessException)
                {
                    continue;
                }
                if (!string.Equals(still, entry, StringComparison.Ordinal) || age <= plan.SetSeconds) continue;
                string stem = WorkQueue.StemOf(entry);
                Console.Error.WriteLine(
                    $"script oracle: the set {stem} ran past the per-set bound of {plan.SetSeconds} s "
                    + $"({RunPlan.SetSecondsVariable}, {RunPlan.MinSetSeconds} to {RunPlan.MaxSetSeconds}); "
                    + $"child {childIndex} (pid {holder.Pid}) is stopped and the other children finish");
                bool named = WorkQueue.Fail(runRoot, childIndex, entry, "error", $"ran past the per-set bound of {plan.SetSeconds} s");
                if (named)
                {
                    holder.StopNamed = true;
                    holder.Stop("its set " + stem + " ran past the per-set bound");
                }
            }

            foreach (ChildProcess child in started)
            {
                if (child.Reaped || !child.Process.HasExited) continue;
                child.ExitCode = child.Process.ExitCode;
                WorkQueue.TryDeleteBusy(runRoot, child.Index);
                int? code = child.ExitCode;
                child.Stop(null);
                Console.Error.WriteLine($"script oracle: child {child.Index} (pid {child.Pid}) ended with exit code {code}");
            }

            int answered = WorkQueue.Count(runRoot, WorkQueue.Done) + WorkQueue.Count(runRoot, WorkQueue.Failed);
            if (answered >= todo) break;
            if (started.Any(c => c.Running))
            {
                Thread.Sleep(PollMilliseconds);
                continue;
            }
            // Nothing is recording and the queue still holds sets: they were
            // never reached, or a child died holding them. Every one of them is
            // named, so a stop is never mistaken for a clean run.
            foreach (string folder in new[] { WorkQueue.Pending, WorkQueue.Claimed })
                foreach (string entry in WorkQueue.Entries(runRoot, folder))
                    WorkQueue.Fail(runRoot, -1, entry, "error", "no child was left to record it");
            break;
        }

        // Every set is answered for; a child that is still ending itself gets a
        // grace, and then the parent stops the ones it started.
        var until = DateTime.UtcNow + DrainGrace;
        while (started.Any(c => c.Running) && DateTime.UtcNow < until) Thread.Sleep(PollMilliseconds);
        foreach (ChildProcess child in started.Where(c => c.Running))
        {
            Console.Error.WriteLine(
                $"script oracle: child {child.Index} (pid {child.Pid}) was still running after every set was answered for and is stopped");
            child.Stop("every set was answered for");
        }
    }

    /// <summary>
    /// Reads the sets the children staged, in the order the run has always listed
    /// them, and answers for the sets that stopped.
    /// </summary>
    private static int Gather(string runRoot, List<RecordingSet> todo, Collected result,
        List<ChildProcess> started, TimeSpan phase)
    {
        var answered = new HashSet<string>(WorkQueue.Answered(runRoot), StringComparer.Ordinal);
        var problems = new List<string>();
        var contention = new List<string>();
        var stopped = new HashSet<string>(StringComparer.Ordinal);
        foreach (string entry in WorkQueue.Entries(runRoot, WorkQueue.Failed))
        {
            stopped.Add(entry);
            string kind = "error";
            string problem = "no reason was recorded";
            try
            {
                string[] lines = File.ReadAllLines(Path.Combine(WorkQueue.Folder(runRoot, WorkQueue.Failed), entry));
                if (lines.Length > 0) kind = lines[0];
                if (lines.Length > 1) problem = string.Join(" ", lines[1..]);
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException)
            {
            }
            string named = $"script oracle: the set {WorkQueue.StemOf(entry)} stopped: {problem}";
            if (kind == "contention") contention.Add(named);
            else problems.Add(named);
        }

        for (int i = 0; i < todo.Count; i++)
        {
            RecordingSet set = todo[i];
            string entry = result.EntryOf[i];
            // A set the queue answered for as stopped is already named above with
            // its own reason; a second line for the same set would read as a
            // second fault where there was one.
            if (stopped.Contains(entry)) continue;
            if (!answered.Contains(entry))
            {
                problems.Add($"script oracle: the set {set.Name} was never answered for");
                continue;
            }
            string staged = WorkQueue.Staged(runRoot, set.Name);
            if (!WorkQueue.Exists(Path.Combine(staged, set.Name + ".txt")))
            {
                problems.Add($"script oracle: the set {set.Name} is answered for but staged no recording");
                continue;
            }
            try
            {
                byte[] recording = File.ReadAllBytes(Path.Combine(staged, set.Name + ".txt"));
                result.Files.Add((set.Name + ".txt", recording));
                // What the child staged, and not what this process would have
                // staged: a set's inputs are not all known until its sections have
                // run. `RegionSayOwnerSay.cs` declares `m_scripts` at 246, clears
                // and fills it in `Record` (250-254), adds to it at 857-858 and
                // yields it as its `Inputs` (260), so the parent's own copy of
                // that set — which never runs a section — lists none of the
                // fourteen scripts the run rezzed, and the run's check for a file
                // no set writes would name every one of them as a stray. The
                // staged folder is the child's account of what the run produced,
                // and its bytes are the ones `ChildRun.Stage` wrote.
                foreach (string path in Directory.GetFiles(staged).OrderBy(path => path, StringComparer.Ordinal))
                {
                    string name = Path.GetFileName(path);
                    if (name == set.Name + ".txt" || name == set.Name + ".sha256") continue;
                    result.Files.Add((name, File.ReadAllBytes(path)));
                }
                foreach (var (name, _) in set.Inputs)
                {
                    if (!WorkQueue.Exists(Path.Combine(staged, name)))
                        problems.Add($"script oracle: the set {set.Name} staged no {name}");
                }
                // The digest of the recording this process read a moment ago, and
                // not a digest a child computed and staged beside it (Q853's
                // review: one completed set's staged digest was replaced with 64
                // zeros while the next set ran, the parent copied the zeros into
                // its output and `generate` published them and answered 0). The
                // row asks for the digest of what the run recorded, the parent
                // holds those bytes in `recording` and hands the same array on to
                // `Program.Main` to write, so it computes the digest from them and
                // not from a file it did not read. `ChildRun.Stage` stages none.
                result.Files.Add((set.Name + ".sha256",
                    Encoding.UTF8.GetBytes(Program.Hex(SHA256.HashData(recording)) + "\n")));
                // Both halves of the pair are clock-borne: the recording carries
                // the instants, and its digest is the digest of a recording this
                // run cannot reproduce.
                if (set.ClockRecorded)
                {
                    result.Clocked.Add(set.Name + ".txt");
                    result.Clocked.Add(set.Name + ".sha256");
                }
            }
            catch (IOException e)
            {
                problems.Add($"script oracle: the set {set.Name}'s staged files could not be read: {e.Message}");
            }
        }

        // Every child this run started is accounted for here, and not only through
        // the queue (Q853's review). The queue records what a *set* did; a child
        // records nothing about how it ended. In a fault-injection run the only
        // child staged `expr` and then exited 23, the parent logged the 23, printed
        // that the fixtures matched and answered 0 from the set markers alone. Three
        // endings the queue cannot see: a child that ends itself with a code of its
        // own; a child the parent stopped after the shutdown grace, which never
        // answers at all; and a child that ends inside that grace, after `Watch`'s
        // reap pass has run and while the run still holds its handle.
        foreach (ChildProcess child in started)
        {
            if (child.StoppedWhile is not null)
            {
                // A stop the queue already names against a set is not named twice;
                // one it does not name — the grace stop, and a bound stop whose
                // recording won — is the run's own act and has to be.
                if (!child.StopNamed)
                    problems.Add($"script oracle: child {child.Index} (pid {child.Pid}) was stopped by the run "
                        + $"({child.StoppedWhile}) and no recorded failure names it");
                continue;
            }
            // A child that ended inside the shutdown grace was never reaped by
            // `Watch`'s pass, which runs before the grace, and the run still holds
            // its handle. Its code is read here rather than answered for as one
            // nobody read, which would fail a clean run.
            int? code = child.ExitCode;
            if (code is null && !child.Reaped)
            {
                try
                {
                    if (child.Process.HasExited) code = child.Process.ExitCode;
                }
                catch (InvalidOperationException)
                {
                }
            }
            if (code is null)
            {
                problems.Add(child.Running
                    ? $"script oracle: child {child.Index} (pid {child.Pid}) was still running when the run answered"
                    : $"script oracle: child {child.Index} (pid {child.Pid}) ended and the parent never read its exit code");
            }
            else if (code == HostLock.ContentionExitCode)
            {
                // The same stop the queue names against the set that met Q840's
                // lock, seen from the child. Counting it as a fault here would turn
                // the run's 3 into a 1 and lose the answer the Rust runner reads.
                contention.Add($"script oracle: child {child.Index} (pid {child.Pid}) ended with the host-contention code {code}");
            }
            else if (code != 0)
            {
                problems.Add($"script oracle: child {child.Index} (pid {child.Pid}) ended with exit code {code}");
            }
        }

        foreach (string problem in problems) Console.Error.WriteLine(problem);
        foreach (string problem in contention) Console.Error.WriteLine(problem);
        Report(runRoot, todo.Count, started, phase);

        if (problems.Count != 0) return 1;
        if (contention.Count != 0) return HostLock.ContentionExitCode;
        return 0;
    }

    /// <summary>
    /// The run's own timings and the memory its children held: the seconds each
    /// set measured, the slowest five, the most one child was seen to take, and
    /// the wall time of the recording phase. This is the measurement a
    /// side-by-side run owes its reader, and what a second run of the same sets is
    /// compared against.
    /// </summary>
    private static void Report(string runRoot, int todo, List<ChildProcess> started, TimeSpan phase)
    {
        var timings = new List<(string Stem, double Seconds)>();
        foreach (string entry in WorkQueue.Entries(runRoot, WorkQueue.Timing))
        {
            try
            {
                string[] lines = File.ReadAllLines(Path.Combine(WorkQueue.Folder(runRoot, WorkQueue.Timing), entry));
                if (lines.Length == 0) continue;
                string[] fields = lines[0].Split('\t');
                // The child writes the stem, its seconds and the child that measured
                // them (`ChildRun.Run`), so the count is a floor and not an equal:
                // asking for exactly two read no timing at all and the line below
                // never printed, which is how Q853's first complete run came to
                // report neither the slowest sets nor the seconds between them.
                if (fields.Length >= 2
                    && double.TryParse(fields[1], NumberStyles.Float, CultureInfo.InvariantCulture, out double seconds))
                    timings.Add((WorkQueue.StemOf(entry), seconds));
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException or FormatException)
            {
            }
        }
        if (timings.Count != 0)
        {
            timings.Sort((a, b) => b.Seconds.CompareTo(a.Seconds));
            Console.WriteLine(
                $"script oracle: {timings.Count} of {todo} set(s) measured, {timings.Sum(t => t.Seconds).ToString("F1", CultureInfo.InvariantCulture)} s "
                + "of recording across the children; slowest "
                + string.Join(", ", timings.Take(5).Select(t => $"{t.Stem} {t.Seconds.ToString("F1", CultureInfo.InvariantCulture)} s")));
        }
        int measured = started.Count(c => c.PeakBytes > 0);
        if (measured != 0)
            Console.WriteLine(
                $"script oracle: one child took up to {(started.Max(c => c.PeakBytes) / (1024.0 * 1024.0)).ToString("F0", CultureInfo.InvariantCulture)} MiB "
                + $"({measured} of {started.Count} children reported a size)");
        Console.WriteLine($"script oracle: recording took {phase.TotalSeconds.ToString("F1", CultureInfo.InvariantCulture)} s wall clock");
    }
}

/// <summary>What the parent hands the verdict: the sets, the files and the sets the run answered for.</summary>
internal sealed class Collected
{
    public int ExitCode { get; set; }
    public List<RecordingSet> All { get; set; } = new();
    public List<RecordingSet> Selected { get; set; } = new();
    public List<(string Name, byte[] Bytes)> Files { get; set; } = new();
    public HashSet<string> Kept { get; set; } = new(StringComparer.Ordinal);
    public HashSet<string> Clocked { get; set; } = new(StringComparer.Ordinal);
    public string? RunRoot { get; set; }
    public bool Partial { get; set; }

    /// <summary>
    /// The queue entry of every set this run takes, in the run's own order: the
    /// names the parent wrote into the queue and a child claimed, so the entry the
    /// parent looks for is the one a child recorded.
    /// </summary>
    public List<string> EntryOf { get; set; } = new();
}

/// <summary>
/// One child: it takes sets from the queue until the queue holds none, and it works
/// in a folder of its own under the run root.
/// </summary>
internal static class ChildRun
{
    /// <summary>
    /// This child's own folder under the run root, set before the first set is
    /// claimed. A set that needs a folder no other process on the host may share
    /// takes it from <see cref="OwnFolder"/>. It is not the process's working
    /// directory, which is the assembly folder — see the header of this file and
    /// `ParentRun.Start` (Q853).
    /// </summary>
    public static string? WorkFolder { get; private set; }

    /// <summary>
    /// A folder of this child's own, made and emptied, for what one set needs that
    /// no other process on the host may share: a bytecode cache, a temporary file.
    /// It throws when the process is not a child of a run, which is the only way
    /// this can be reached, a set recording inside a child.
    /// </summary>
    public static string OwnFolder(string name)
    {
        string folder = Path.Combine(
            WorkFolder ?? throw new InvalidOperationException(
                $"{name} asked for a folder of its own outside a run's child"),
            name);
        if (Directory.Exists(folder)) Directory.Delete(folder, true);
        Directory.CreateDirectory(folder);
        return folder;
    }

    /// <summary>Records the sets the queue holds, and answers the tool's code for the run.</summary>
    public static int Run(RunPlan plan)
    {
        string runRoot = plan.RunRoot!;
        int child = plan.Child!.Value;
        WorkFolder = plan.WorkFolder;
        Dictionary<string, RecordingSet> byName;
        try
        {
            byName = RecordingSet.Discover().ToDictionary(s => s.Name, StringComparer.Ordinal);
        }
        catch (Exception e)
        {
            Console.Error.WriteLine($"script oracle: child {child} could not find the recording sets: {e.Message}");
            return 1;
        }

        var utf8 = new UTF8Encoding(encoderShouldEmitUTF8Identifier: false);
        int recorded = 0;
        bool anyError = false;
        bool anyContention = false;
        while (true)
        {
            string? entry = WorkQueue.Claim(runRoot, child);
            if (entry is null) break;
            string stem = WorkQueue.StemOf(entry);
            var watch = Stopwatch.StartNew();
            try
            {
                if (!byName.TryGetValue(stem, out RecordingSet? set))
                    throw new InvalidOperationException($"the queue holds a set '{stem}' this build does not carry");
                // A set that uses something of which the host has only one holds
                // the one whole-host lock for the whole of its Record, exactly as
                // it did before the run had children (Q840). The wait for that
                // lock is not this set's own time: it is bounded by
                // FERROAN_SCRIPT_ORACLE_LOCK_TIMEOUT — 1800 s by default, longer
                // than the per-set bound — and it answers the contention code
                // when it runs out. So the child keeps its busy file fresh while
                // it waits and again once the lock is its own, and the parent's
                // bound measures the recording and not the wait
                // (WorkQueue.TouchBusy, HostLock.Acquire's waiting hook).
                string text;
                if (set.NeedsHostLock)
                {
                    using (HostLock.Acquire(plan.Action, stem, waiting: () => WorkQueue.TouchBusy(runRoot, child, entry)))
                    {
                        WorkQueue.TouchBusy(runRoot, child, entry);
                        text = set.Record(plan.Revision, plan.Yengine);
                    }
                }
                else
                {
                    text = set.Record(plan.Revision, plan.Yengine);
                }
                watch.Stop();
                Stage(plan, utf8, set, text);
                WorkQueue.Time(runRoot, entry,
                    stem + "\t" + watch.Elapsed.TotalSeconds.ToString("F3", CultureInfo.InvariantCulture)
                    + "\tchild " + child.ToString(CultureInfo.InvariantCulture));
                WorkQueue.Recorded(runRoot, child, entry);
                recorded++;
                Console.WriteLine(
                    $"script oracle: child {child} recorded {stem} in {watch.Elapsed.TotalSeconds.ToString("F1", CultureInfo.InvariantCulture)} s");
            }
            catch (HostContentionException e)
            {
                watch.Stop();
                anyContention = true;
                Console.Error.WriteLine($"script oracle: child {child}: the set {stem} stopped on the host lock: {e.Message}");
                WorkQueue.Fail(runRoot, child, entry, "contention", e.Message);
            }
            catch (Exception e)
            {
                watch.Stop();
                anyError = true;
                Console.Error.WriteLine($"script oracle: child {child}: the set {stem} failed: {e}");
                WorkQueue.Fail(runRoot, child, entry, "error", e.Message);
            }
        }

        Console.WriteLine($"script oracle: child {child} finished ({recorded} set(s) recorded)");
        if (anyError) return 1;
        if (anyContention) return HostLock.ContentionExitCode;
        return 0;
    }

    /// <summary>
    /// Writes one set's files where the parent reads them: its recording and the
    /// input files it lists. The parent writes them into the fixture directory, so
    /// a run that stopped leaves nothing half written there. It computes the
    /// recording's digest itself and stages none (Q853's review).
    /// </summary>
    private static void Stage(RunPlan plan, UTF8Encoding utf8, RecordingSet set, string text)
    {
        // Every name is settled before one byte is written (Q853's review: a set
        // supplying two different `expr.lsl` inputs wrote the first and then the
        // second over it, and by the time `Program.Main` checked the staged list
        // there was one file where two had been asked for — and the run passed,
        // because the bytes that survived happened to match the fixture). A set's
        // inputs are not all known until its sections have run, so this is the
        // earliest place the whole list exists, and the only place a collision can
        // still be reported against the set that produced it. The list is read once
        // and used twice: `RegionSayOwnerSay.cs` yields its inputs from a field its
        // own sections fill (246, 250-254, 260), so two reads need not agree.
        var inputs = set.Inputs.ToList();
        var names = new HashSet<string>(StringComparer.Ordinal) { set.Name + ".txt", set.Name + ".sha256" };
        foreach (var (name, _) in inputs)
        {
            if (!RecordingSet.IsFileName(name) || !names.Add(name))
                throw new InvalidOperationException(
                    $"the set {set.Name} lists an input named '{name}', which is not a usable file name "
                    + "or which this set's recording, digest or another input already claims");
        }

        string folder = WorkQueue.Staged(plan.RunRoot!, set.Name);
        Directory.CreateDirectory(folder);
        byte[] recording = utf8.GetBytes(text);
        File.WriteAllBytes(Path.Combine(folder, set.Name + ".txt"), recording);
        foreach (var (name, input) in inputs) File.WriteAllBytes(Path.Combine(folder, name), utf8.GetBytes(input));
    }
}
