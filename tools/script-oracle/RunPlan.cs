// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// One run of the script oracle, as its arguments and the environment say it
// (Q853).
//
// A complete `generate` or `verify` records every set in one process one after
// another, and most of its half hour is waiting: a set builds a harness, pumps
// the engine's DoWork by hand and waits for the pump, so the process uses well
// under a tenth of one core. This plan is what lets the parent record the sets
// side by side instead. It carries the action, the fixture directory and the
// revision exactly as before, and adds the three things a side-by-side run
// needs: how many children to start, which sets to take (`--only`), and — for a
// child — the ordinal of the process and the folder the parent prepared for it.
//
// A child is the same executable started again with `--child <k> --run-root
// <path>`. It is a process and not a thread because the sets share the pin's
// process-wide statics: the culture and the time zone, `YEngineProcessState`'s
// gate over YEngine's compiler statics, and the assembly caches. Two children
// never share one of them. Each child has a folder of its own under the run root
// for what a set puts beside its recording and for the saved state its engines
// open (WorkerState.cs), but its working directory is the assembly folder,
// because the pin loads its service assemblies by bare dll name from there
// (SceneHelpers.cs 102 and 220); the one file that folder's default database
// lives in belongs to no run and is opened by none, and the one set that gives
// each of its sections a folder of its own still does (Sets/OsslLinkInventory.cs).
//
// The bounds below are arguments of this tool and not sizes of data the server
// reads from outside, so they follow Q840's host-lock bound and carry no
// docs/limits row: docs/limits holds one file per id in
// crates/ferroan-diag/src/catalog.rs, and a C# tool has no const there.

using System.Globalization;

namespace Ferroan.ScriptOracle;

/// <summary>
/// Why the arguments could not be read. The message is the tool's own usage
/// problem, and <c>Program.Main</c> answers it with the usage code.
/// </summary>
internal sealed class UsageProblem : Exception
{
    public UsageProblem(string message) : base(message) { }
}

/// <summary>One run's plan: the parent's, or one child's.</summary>
internal sealed class RunPlan
{
    /// <summary>The most children one run starts, whatever the flag or the environment asks for.</summary>
    public const int MaxChildren = 16;

    /// <summary>The children one run starts when nothing says otherwise.</summary>
    public const int DefaultChildren = 6;

    /// <summary>The flag and the environment variable that change the number.</summary>
    public const string ChildrenFlag = "--jobs";
    public const string ChildrenVariable = "FERROAN_SCRIPT_ORACLE_JOBS";

    /// <summary>
    /// The per-set wall-clock bound, generous, and named in the message that trips
    /// it. It measures one set's own recording and not the wait for Q840's
    /// whole-host lock: a child waiting for that lock keeps its busy file fresh
    /// (`WorkQueue.TouchBusy`), because the wait is bounded by
    /// `FERROAN_SCRIPT_ORACLE_LOCK_TIMEOUT` — 1800 s by default, twice this one —
    /// and answers the contention code when it runs out. A child stopped in the
    /// middle of it would be recorded as an `error`, and the run would answer 1
    /// naming the bound instead of 3 naming the host.
    /// </summary>
    public const int DefaultSetSeconds = 900;
    public const string SetSecondsVariable = "FERROAN_SCRIPT_ORACLE_SET_TIMEOUT";
    public const int MaxSetSeconds = 86_400;
    public const int MinSetSeconds = 10;

    /// <summary>`generate` or `verify`.</summary>
    public required string Action { get; init; }

    /// <summary>The fixture directory, absolute.</summary>
    public required string Directory { get; init; }

    /// <summary>The pin revision the recordings name.</summary>
    public required string Revision { get; init; }

    /// <summary>Whether YEngine is registered first, as on a region running both engines.</summary>
    public required bool Yengine { get; init; }

    /// <summary>The sets this run takes. Null: every discovered set.</summary>
    public string[]? Only { get; init; }

    /// <summary>How many children the parent starts, at least one and at most the set count.</summary>
    public required int Children { get; init; }

    /// <summary>The per-set wall-clock bound in seconds.</summary>
    public required int SetSeconds { get; init; }

    /// <summary>
    /// This process's ordinal among the run's children, or null for the parent.
    /// A child is the tool started again, so it is the same parse with this set.
    /// </summary>
    public int? Child { get; init; }

    /// <summary>The folder the parent prepared: the work queue, the staging and the child folders.</summary>
    public string? RunRoot { get; init; }

    /// <summary>Whether this process is a child rather than the parent.</summary>
    public bool IsChild => Child is not null;

    /// <summary>
    /// This child's folder under the run root, where a set of it puts what no other
    /// process on the host may share and where its engines keep their saved state
    /// (`WorkerState`). It is not the child's working directory, which is the
    /// assembly folder because the pin loads its service assemblies by bare dll
    /// name from there (`SceneHelpers.cs` 102 and 220); the folder goes with the
    /// run (Q853).
    /// </summary>
    public string WorkFolder =>
        Path.Combine(RunRoot ?? throw new InvalidOperationException("a child has no run root"),
            "work", "child-" + Child!.Value.ToString(CultureInfo.InvariantCulture));

    public const string Usage =
        "usage: ScriptOracle generate|verify <directory> --revision <sha> [--yengine] [--jobs <n>] [--only <set>[,<set>]], or hostlock probe|hold <seconds>|wait <seconds>, or tapwitness";

    /// <summary>Reads the arguments. Throws <see cref="UsageProblem"/> with the tool's own words.</summary>
    public static RunPlan Parse(string[] args)
    {
        var positional = new List<string>();
        bool yengine = false;
        int? children = null;
        int? child = null;
        string? runRoot = null;
        string[]? only = null;
        for (int i = 0; i < args.Length; i++)
        {
            string arg = args[i];
            switch (arg)
            {
                case "--yengine":
                    yengine = true;
                    break;
                case "--revision":
                    // Part of the positional shape the tool has always taken.
                    positional.Add(arg);
                    break;
                case "--jobs":
                    children = Number(args, ref i, arg, 1, MaxChildren);
                    break;
                case "--only":
                    only = Names(args, ref i, arg);
                    break;
                case "--child":
                    child = Number(args, ref i, arg, 0, int.MaxValue);
                    break;
                case "--run-root":
                    runRoot = Value(args, ref i, arg);
                    if (!Path.IsPathRooted(runRoot))
                        throw new UsageProblem($"{arg} needs an absolute path, not '{runRoot}'");
                    break;
                default:
                    if (arg.StartsWith("--", StringComparison.Ordinal))
                        throw new UsageProblem($"unknown option {arg}");
                    positional.Add(arg);
                    break;
            }
        }

        if (positional.Count != 4
            || (positional[0] != "generate" && positional[0] != "verify")
            || positional[2] != "--revision")
            throw new UsageProblem(Usage);

        string action = positional[0];
        string directory = Path.GetFullPath(positional[1]);
        string revision = positional[3];
        if (revision.Length == 0)
            throw new UsageProblem("--revision needs a revision");

        if ((child is null) != (runRoot is null))
            throw new UsageProblem("--child and --run-root come together");
        if (child is not null && only is not null)
            throw new UsageProblem($"{ChildrenFlag} and --only belong to the parent; a child takes the sets the queue holds");

        return new RunPlan
        {
            Action = action,
            Directory = directory,
            Revision = revision,
            Yengine = yengine,
            Only = only,
            Children = children ?? FromEnvironment(ChildrenVariable, DefaultChildren, 1, MaxChildren),
            SetSeconds = FromEnvironment(SetSecondsVariable, DefaultSetSeconds, MinSetSeconds, MaxSetSeconds),
            Child = child,
            RunRoot = runRoot,
        };
    }

    private static int Number(string[] args, ref int i, string flag, int min, int max)
    {
        string raw = Value(args, ref i, flag);
        if (!int.TryParse(raw, NumberStyles.Integer, CultureInfo.InvariantCulture, out int value) || value < min || value > max)
            throw new UsageProblem($"{flag} needs a whole number from {min} to {max}, not '{raw}'");
        return value;
    }

    private static string Value(string[] args, ref int i, string flag)
    {
        if (i + 1 >= args.Length)
            throw new UsageProblem($"{flag} needs a value");
        i++;
        return args[i];
    }

    private static string[] Names(string[] args, ref int i, string flag)
    {
        string raw = Value(args, ref i, flag);
        string[] parts = raw.Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
        if (parts.Length == 0)
            throw new UsageProblem($"{flag} needs at least one recording set name");
        foreach (string part in parts)
        {
            if (part.Length is 0 or > 64 || !part.All(c => c is >= 'a' and <= 'z' || c is >= '0' and <= '9' || c == '-'))
                throw new UsageProblem($"{flag} names '{part}', which is not a recording set name (lowercase letters, digits and hyphens)");
        }
        return parts;
    }

    private static int FromEnvironment(string variable, int fallback, int min, int max)
    {
        string? raw = Environment.GetEnvironmentVariable(variable);
        if (string.IsNullOrEmpty(raw)) return fallback;
        if (int.TryParse(raw, NumberStyles.Integer, CultureInfo.InvariantCulture, out int value) && value >= min && value <= max)
            return value;
        Console.Error.WriteLine(
            $"script oracle: ignoring {variable}='{raw}' (a whole number from {min} to {max}); using {fallback}");
        return fallback;
    }
}