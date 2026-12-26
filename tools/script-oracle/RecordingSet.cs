// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

namespace Ferroan.ScriptOracle;

/// <summary>
/// One recording set of the script oracle: one run on the pin's engine and the files it writes. A row adds a set by
/// adding one file under Sets/ with a subclass of this; nothing lists the sets. The tool finds every concrete
/// subclass in this assembly (<see cref="Discover"/>), runs them in ordinal order of <see cref="Name"/>, and writes
/// <c>&lt;Name&gt;.txt</c>, the <see cref="Inputs"/>, and <c>&lt;Name&gt;.sha256</c> (the SHA-256 of
/// <c>&lt;Name&gt;.txt</c>, lowercase hex and a newline). Every run builds its own harness; a set must not rely on
/// another set having run before it.
/// </summary>
internal abstract class RecordingSet
{
    /// <summary>The file stem of the recording: lowercase letters, digits and hyphens.</summary>
    public abstract string Name { get; }

    /// <summary>Runs the set on the pin's engine and returns the recording's text.</summary>
    public abstract string Record(string revision, bool yengine);

    /// <summary>The other files the set writes beside its recording (its script, a case list), by file name.</summary>
    public virtual IEnumerable<(string Name, string Text)> Inputs => Array.Empty<(string, string)>();

    /// <summary>
    /// Whether the recording names the platform it was taken on, on a `platform` line after its `pin` line.
    /// Such a recording's bits belong to that host — a hardware sqrt's NaN sign is the platform's and the .NET
    /// build's — so the tool keeps the committed pair and skips its comparison on any other host, for both
    /// actions, and says which of the two it did. Only a set whose second line really carries the platform
    /// may answer true; the guard reads the file on disk, so a set that answers true without the line is
    /// recorded on every host.
    /// </summary>
    public virtual bool PlatformRecorded => false;

    /// <summary>
    /// Whether the recording names the arithmetic path it was taken on, on an `arithmetic` line after its
    /// `pin` line. The pin's OpenMetaverse rotation methods branch on `Sse41.IsSupported`, so a bits
    /// recording belongs to the path its host answers (Q338's two rot-first-bits sets): like a platform
    /// recording, the tool keeps the committed pair and skips its comparison on any host whose answer
    /// differs, for both actions, and says which of the two it did. Only a set whose second line really
    /// carries the path may answer true; the guard reads the file on disk, so a set that answers true
    /// without the line is recorded on every host.
    /// </summary>
    public virtual bool ArithmeticRecorded => false;

    /// <summary>
    /// Whether the recording carries lines whose answer is a function of the wall clock at the instant the set ran,
    /// on lines that begin `clock `. The clock some ported methods read has no seam to inject —
    /// `EnvironmentModule.GetDayFractionTime` (Pin10 `7dbaf74dd6`, 1013-1018) calls
    /// `Util.UnixTimeSinceEpochSecs` inside the method, and `Util.cs` 1136-1140 reads `DateTime.UtcNow` directly — so
    /// the answer cannot be fixed by the rig, and a recording that carries one cannot be reproduced byte for byte.
    /// Such a set writes the instant beside each answer (`clock t &lt;before&gt; &lt;after&gt; answer &lt;value&gt;`, the two instants read
    /// either side of the call) so a replay can recompute the arithmetic at the pin's own time, and the tool masks
    /// every `clock ` line to `clock *` on both sides before it compares: `verify` proves the recording's structure
    /// and everything that is not the clock, and the replay proves the numbers.
    /// <para>
    /// This is not the shape <see cref="PlatformRecorded"/> and <see cref="ArithmeticRecorded"/> take. Those two
    /// skip the comparison whole on a host whose answer differs, because the bits themselves belong to the host;
    /// here the file is compared on every host, and only the clock's own words are masked. The other shape a
    /// clock-bearing set could take is the `time` set's verdicts — five "true" lines and never the clock's
    /// values — which keeps the file reproducible but records nothing a replay can recompute; Q803's manager
    /// chose the instant over the verdict for that reason.
    /// </para>
    /// </summary>
    public virtual bool ClockRecorded => false;

    /// <summary>
    /// Whether the set uses something of which the host has only one — a fixed
    /// TCP port it binds or probes, or a fixed path under the host's temp
    /// directory (<see cref="HostLock"/>). Such a set answers true, and the tool
    /// holds the one whole-host lock for the whole of its <see cref="Record"/>:
    /// from before the set's first bind until its last listener is closed, so two
    /// runs started on one computer take turns over those sets and run every
    /// other set side by side (Q840). The system releases the lock when the
    /// holding process dies; a waiting run says once a minute who holds it and
    /// stops past its bound with <see cref="HostContentionException"/>, which is
    /// host contention and not a difference to the recording.
    /// </summary>
    public virtual bool NeedsHostLock => false;

    /// <summary>Every recording set in this assembly, in ordinal order of name. Two sets with one name fail.</summary>
    public static List<RecordingSet> Discover()
    {
        List<RecordingSet> sets = typeof(RecordingSet).Assembly.GetTypes()
            .Where(t => t.IsClass && !t.IsAbstract && typeof(RecordingSet).IsAssignableFrom(t))
            .Select(Construct)
            .OrderBy(s => s.Name, StringComparer.Ordinal)
            .ToList();
        for (int i = 0; i < sets.Count; i++)
        {
            if (!IsStem(sets[i].Name))
                throw new InvalidOperationException($"recording set {sets[i].GetType().Name} has the name '{sets[i].Name}'");
            if (i > 0 && sets[i].Name == sets[i - 1].Name)
                throw new InvalidOperationException($"two recording sets are named '{sets[i].Name}'");
        }
        if (sets.Count == 0) throw new InvalidOperationException("no recording sets were found");
        return sets;
    }

    /// <summary>
    /// One set's instance. A set with no parameterless constructor cannot be
    /// created, and <see cref="Activator.CreateInstance(Type, bool)"/> reports
    /// that as a <see cref="MissingMethodException"/> naming the constructor it
    /// looked for; this names the set instead, for the row author who adds it.
    /// </summary>
    private static RecordingSet Construct(Type type)
    {
        try
        {
            return (RecordingSet)Activator.CreateInstance(type, nonPublic: true)!;
        }
        catch (MissingMethodException)
        {
            throw new InvalidOperationException(
                $"recording set {type.Name} needs a parameterless constructor");
        }
    }

    /// <summary>Whether a file name a set writes is a stem, a dot, and a lowercase extension.</summary>
    public static bool IsFileName(string name)
    {
        int dot = name.LastIndexOf('.');
        return dot > 0 && IsStem(name[..dot]) && name.Length - dot - 1 is > 0 and <= 8
            && name[(dot + 1)..].All(c => c is >= 'a' and <= 'z' || c is >= '0' and <= '9');
    }

    private static bool IsStem(string stem)
        => stem.Length is > 0 and <= 64 && stem.All(c => c is >= 'a' and <= 'z' || c is >= '0' and <= '9' || c == '-');
}
