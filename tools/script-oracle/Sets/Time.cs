// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// time.txt: Q510's Time row (P4.G12.13) recording — llGetWallclock,
// llGetTime, llResetTime, llGetAndResetTime, llGetDate, llGetTimestamp,
// llGetGMTclock and llGetUnixTime on the pin's engine — seven sections:
//
// - script-time: the harness clock frozen (Clock.SetSourceForTesting, the
//   seam the pin's own runtime tests use) and moved by hand. The script
//   reads llGetTime at a fresh start (0), after steps of 2500 ms, 750 ms,
//   the 90061 ms span and the two large spans the probe measured (16779717
//   ms and 17779717 ms from the last reset), takes llGetAndResetTime's
//   elapsed and then 0, and llResetTime's 0. Every read is the script's own
//   exact F text, and every read is cross-checked against the engine's own
//   RuntimeState.TotalRuntime at the same step (the engine-read lines), so
//   the recording carries the pin's float arithmetic bit for bit — the
//   values the Q510 probe measured on this host, the probe committed as
//   `tools/time-oracle` and its recording under
//   `fixtures/time-row/measurements.txt`.
// - wallclock-pacific: GetWallclockTimeZone = America/Los_Angeles, and the
//   pin's WallclockUtcNow seam (LSLSystemAPI.cs 1886) set per case to the
//   probe's ten instants: the spring-forward jump 7199 -> 10800 across
//   2026-03-08T10:00Z with the second before it, the fall-back 7199 -> 3600
//   across 2026-11-01T09:00Z with the second before it and the hour after,
//   midnight and the day's last millisecond, a winter and a summer
//   noon-and-a-half, and the spring jump's own second at a 0.750 fraction —
//   three of the ten carrying a sub-second fraction (41445.5 -> 41445,
//   86399.999 -> 86399, 7199.75 -> 7199), which is what tells a truncating
//   wall clock from a rounding one.
// - wallclock-yengine: the same Pacific zone under [YEngine]'s key alone, the
//   pin's second-key shape (LSLSystemAPI.cs 1900-1905, and the pin's own
//   YEngineSettingAloneIsFollowed). The lines are the Pacific section's: the
//   second key is followed.
// - wallclock-both: both keys set, [InWorldz.Phlox] to America/Los_Angeles and
//   [YEngine] to Asia/Tokyo, the pin's PhloxSettingWinsOverYEngine. The lines
//   are the Pacific section's again: nine hours of precedence, so a resolver
//   that read the second key last or first reads Tokyo's numbers and fails.
// - wallclock-utc: the same script and instants with no zone configured —
//   the pin's UTC case, the values the unknown section must equal.
// - wallclock-unknown: GetWallclockTimeZone = Not/AZone-Q510, the pin's
//   unknown id: UTC with the warning (WallclockZone.cs 38-40). The values
//   are the UTC section's — the section is the fallback's proof.
// - wall-getters: the four getters with no pin seam (llGetDate,
//   llGetTimestamp, llGetGMTclock, llGetUnixTime read DateTime.UtcNow
//   directly): the script says its live readings, the tool asserts the
//   timestamp's shape and window against its own capture, the date against
//   the timestamp's date part, and the GMT clock and Unix seconds against
//   the capture's second — the Q567 local-time precedent. The recording
//   holds the five verdicts, all "true", never the clock's values.
//
// The Rust compare in crates/ferroan-scene/src/frame/tests/time_replay.rs
// replays each section on the Ferroan frame through the region-start path:
// the script-time steps on the shared clock's frozen cell, the wall sections
// on the frame's two zone keys and its verification cell, the getters on the
// injected instant 2026-03-08T10:00:00.250Z against the probe's exact
// answers. time.lsl is the one script every section runs.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class TimeSet : RecordingSet
    {
        public override string Name => "time";

        public override string Record(string revision, bool yengine) => RunTime(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("time.lsl", TimeScript) };
    }

    // ── The script ─────────────────────────────────────────────────────────────

    // The one script every section runs: the exact-text functions, the live
    // getter readings and the fresh run time in state_entry, and one listen
    // handler driving the rest. "r" reads llGetTime, "x" runs llResetTime,
    // "g" runs llGetAndResetTime, and any other line is a wall-clock case:
    // the case says its own name back with the truncated seconds. The
    // "live-" lines and the "entry" line are the live clock's or the run's
    // own: every section's recorder filters them (the getters section is the
    // only one that reads them, and it records their verdicts).
    private static string TimeScript
    {
        get
        {
            var sb = new StringBuilder(ExactText);
            sb.Append(
                "default\n{\n"
                + "    state_entry()\n"
                + "    {\n"
                + "        llListen(7, \"\", NULL_KEY, \"\");\n"
                + "        llSay(0, \"live-ts \" + llGetTimestamp());\n"
                + "        llSay(0, \"live-date \" + llGetDate());\n"
                + "        llSay(0, \"live-gmt \" + F(llGetGMTclock()));\n"
                + "        llSay(0, \"live-unix \" + (string)llGetUnixTime());\n"
                + "        llSay(0, \"entry \" + F(llGetTime()));\n"
                + "    }\n"
                + "    listen(integer channel, string name, key id, string message)\n"
                + "    {\n"
                + "        if (message == \"r\")\n"
                + "        {\n"
                + "            llSay(0, \"read \" + F(llGetTime()));\n"
                + "        }\n"
                + "        else if (message == \"x\")\n"
                + "        {\n"
                + "            llResetTime();\n"
                + "            llSay(0, \"reset\");\n"
                + "        }\n"
                + "        else if (message == \"g\")\n"
                + "        {\n"
                + "            llSay(0, \"gar \" + F(llGetAndResetTime()));\n"
                + "        }\n"
                + "        else\n"
                + "        {\n"
                + "            llSay(0, message + \" \" + F(llGetWallclock()));\n"
                + "        }\n"
                + "    }\n"
                + "}\n");
            return sb.ToString();
        }
    }

    // ── The runs ───────────────────────────────────────────────────────────────

    private static string RunTime(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        // The script-time section freezes the engine clock; the freeze is
        // lifted before any other section runs, as the timer run lifts it.
        bool frozen = true;
        ulong now = (ulong)Environment.TickCount64;
        InWorldz.Phlox.Util.Clock.SetSourceForTesting(() => frozen ? now : (ulong)Environment.TickCount64);
        try
        {
            RunScriptTimeSection(sb, yengine, ref now);
        }
        finally
        {
            InWorldz.Phlox.Util.Clock.SetSourceForTesting(null);
        }

        RunWallSection(sb, "wallclock-pacific", "America/Los_Angeles", PacificCases, yengine);
        // The two key shapes the pin's own tests name (WallclockTimeZoneTests.cs
        // 49-60): [YEngine]'s key alone is followed, and [InWorldz.Phlox]'s wins
        // when both are set. Both sections answer the Pacific table, so the
        // losing key's zone has to differ from Pacific's at every case: Tokyo is
        // nine hours ahead, so a reversed precedence reads 16245 where the
        // section requires 45045 and the section's own Require fails.
        RunWallSection(sb, "wallclock-yengine", null, PacificCases, yengine, "America/Los_Angeles");
        RunWallSection(sb, "wallclock-both", "America/Los_Angeles", PacificCases, yengine, "Asia/Tokyo");
        RunWallSection(sb, "wallclock-utc", null, UtcCases, yengine);
        RunWallSection(sb, "wallclock-unknown", "Not/AZone-Q510", UtcCases, yengine);
        RunWallGettersSection(sb, yengine);
        return sb.ToString();
    }

    /// <summary>
    /// A harness for the time sections: the Chat config and module the said
    /// runs use, the chat throttle off (the frozen clock never meets llSay's
    /// 15 ms pause, as the timer and reset runs turn it off), no per-script
    /// listen-event cap, and — when the section names them — the zones the
    /// pin's `WallclockTimeZone` reads, from [InWorldz.Phlox] and from
    /// [YEngine] (LSLSystemAPI.cs 1895-1910).
    /// </summary>
    private static SchedulerHarness TimeHarness(bool yengine, string? zoneId, string? yengineZoneId = null)
    {
        var h = new SchedulerHarness(
            cfg =>
            {
                cfg.AddConfig("Chat");
                var phlox = cfg.Configs["InWorldz.Phlox"];
                phlox.Set("ChatThrottle", "false");
                if (zoneId != null)
                {
                    phlox.Set("GetWallclockTimeZone", zoneId);
                }
            },
            withYEngine: yengine);
        // The second key is set after the harness is built, not in the callback
        // above: the callback runs before SchedulerHarness adds its own
        // [YEngine] section (SchedulerHarness.cs 78 against 92), so a callback
        // that added the section first would leave the harness a second one on
        // a YEngine run. The property reads the config lazily at the first
        // llGetWallclock (m_wallclockResolved, LSLSystemAPI.cs 1888-1899), so
        // a key set here is the key it reads. A [YEngine] section carrying only
        // this key is inert on a Phlox run — the pin's own
        // YEngineSettingAloneIsFollowed stands one up the same way.
        if (yengineZoneId != null)
        {
            var yengineConfig = h.Config.Configs["YEngine"] ?? h.Config.AddConfig("YEngine");
            yengineConfig.Set("GetWallclockTimeZone", yengineZoneId);
        }
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        h.Engine.ListenManager.MaxListenEventsPerSecond = 0;
        return h;
    }

    /// <summary>The placed part every section rez's into, as the scale sections place theirs.</summary>
    private static SceneObjectPart TimePart(SchedulerHarness h)
    {
        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = Source,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;
        return part;
    }

    private static int CountSaidPrefix(SchedulerHarness h, string prefix)
        => h.SaidOn.Count(s => s.Channel == 0 && s.Message.StartsWith(prefix, StringComparison.Ordinal));

    private static string SaidPrefix(SchedulerHarness h, string prefix)
        => h.SaidOn
            .First(s => s.Channel == 0 && s.Message.StartsWith(prefix, StringComparison.Ordinal))
            .Message;

    /// <summary>The engine's own run time for the item, as RuntimeState reads it.</summary>
    private static RuntimeState TimeState(SchedulerHarness h, UUID item)
        => (RuntimeState)(h.StateOf(item)
            ?? throw new InvalidOperationException("the time script has no state: " + h.Diagnose(item)));

    // ── The script-time section ────────────────────────────────────────────────

    // One step of the frozen run: the clock's move (ms), the drive line, and
    // what the step proves. The expected values are the pin's own formula —
    // `OtherRuntime + ((now - start) / 1000.0f)` (RuntimeState.cs 296-301)
    // over the step's elapsed milliseconds — which is the conversion the
    // recording ran on this host (tools/time-oracle; the runtime its
    // header names): the 2500 ms step at bits
    // 40200000, 750 at 3f400000, the 90061 ms span at 42b41f3b, the
    // 16779717 ms span at 4683176f and the 17779717 ms span at 468ae76f.
    // The elapsed is carried from the last reset ("x" and "g" start it
    // again), so the deltas below are what makes each span — the script's
    // read, the engine's state and the recording one number.
    private readonly record struct TimeStep(ulong DeltaMs, string Drive, string SaidPrefix, string Fact);

    private static readonly TimeStep[] TimeSteps =
    {
        new(2500, "r", "read ", "the 2500 ms step reads 2.5 s"),
        new(0, "g", "gar ", "the get-and-reset answers the span"),
        new(0, "r", "read ", "the run time starts again at 0"),
        new(0, "x", "reset", "the reset leaves the run time 0"),
        new(0, "r", "read ", "the read after the reset is 0"),
        new(750, "r", "read ", "the 750 ms step reads 0.75 s"),
        new(89311, "r", "read ", "the 90061 ms span reads 90.061 s"),
        new(16689656, "r", "read ", "the 16779717 ms span reads the probe's float"),
        new(1000000, "g", "gar ", "the 17779717 ms span reads the probe's float"),
        new(0, "r", "read ", "the last read after the get-and-reset is 0"),
    };

    private static void RunScriptTimeSection(StringBuilder sb, bool yengine, ref ulong now)
    {
        using var h = TimeHarness(yengine, zoneId: null);
        var part = TimePart(h);
        UUID item = h.RezScriptInto(part, TimeScript);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => CountSaidPrefix(h, "entry ") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the time script never started: " + h.Diagnose(item));

        Line(sb, "section script-time");
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(TimeScript))));

        // The fresh script's first read: exactly 0 on the frozen clock, as
        // the pin's RuntimeState constructor resets at the reading
        // (RuntimeState.cs 403) and the probe measured.
        RequireScriptTime(
            ParseExactText(SaidPrefix(h, "entry ")["entry ".Length..]),
            TimeState(h, item).TotalRuntime,
            0f,
            "the fresh script's first read is not exactly 0");
        Line(sb, "said 0 " + Hex(Encoding.UTF8.GetBytes(SaidPrefix(h, "entry "))));
        Line(sb, "engine-read " + F(TimeState(h, item).TotalRuntime));

        // The start reading the steps measure from: the frozen base, until a
        // reset or a get-and-reset moves it, as ResetRuntime does.
        ulong start = now;
        foreach (TimeStep step in TimeSteps)
        {
            now += step.DeltaMs;
            int before = CountSaidPrefix(h, step.SaidPrefix);
            Drive(h, step.Drive);
            if (!tap.PumpUntil(() => CountSaidPrefix(h, step.SaidPrefix) > before && h.RunStateOf(item) == "Waiting", Cap))
                throw new InvalidOperationException(
                    $"the {step.Drive} drive never said: " + h.Diagnose(item));
            string said = h.SaidOn
                .Last(s => s.Channel == 0 && s.Message.StartsWith(step.SaidPrefix, StringComparison.Ordinal))
                .Message;
            float engineRead = TimeState(h, item).TotalRuntime;
            // The step's fact: the pin's own formula over the elapsed
            // milliseconds since the last reset. A reset or a
            // get-and-reset answers the span and then holds 0, so the
            // said value and the engine's state after it are different
            // numbers — the get-and-reset's is the span, the reset's says
            // nothing — and the start moves with them.
            float span = (now - start) / 1000.0f;
            switch (step.Drive)
            {
                case "r":
                    RequireScriptTime(
                        ParseExactText(said["read ".Length..]),
                        engineRead,
                        span,
                        $"{step.Fact}: the script read {said}, the engine holds {F(engineRead)}");
                    break;
                case "g":
                    Require(
                        FloatBits(ParseExactText(said["gar ".Length..])) == FloatBits(span)
                            && FloatBits(engineRead) == FloatBits(0f),
                        $"{step.Fact}: the script read {said}, the engine holds {F(engineRead)}, the span is {F(span)}");
                    start = now;
                    break;
                case "x":
                    Require(
                        FloatBits(engineRead) == FloatBits(0f),
                        $"{step.Fact}: the engine holds {F(engineRead)} after the reset");
                    start = now;
                    break;
                default:
                    throw new InvalidOperationException("unknown drive " + step.Drive);
            }
            Line(sb, "said 0 " + Hex(Encoding.UTF8.GetBytes(said)));
            Line(sb, "engine-read " + F(engineRead));
        }
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the time script is " + h.RunStateOf(item));
        if (tap.Queue().Count != 0)
            throw new InvalidOperationException("the time run left " + tap.Queue().Count + " events queued");
        Line(sb, "queue " + tap.Queue().Count);
    }

    /// <summary>
    /// One script read against the engine's state and the step's expected
    /// value: all three the same float, bit for bit. The script's F text is
    /// exact on both engines, so the compare is the bits, never a decimal.
    /// </summary>
    private static void RequireScriptTime(float said, float engineRead, float expected, string problem)
    {
        Require(
            FloatBits(said) == FloatBits(engineRead),
            $"the script read {F(said)} and the engine holds {F(engineRead)}: {problem}");
        Require(
            FloatBits(engineRead) == FloatBits(expected),
            $"the engine holds {F(engineRead)}, not {F(expected)}: {problem}");
    }

    // ── The wall-clock sections ────────────────────────────────────────────────

    // The probe's instants (2026, both Pacific daylight changes, midnight and
    // the day's last second, the fractional pair): (name, the seam's instant,
    // the value the section's zone answers). The Pacific values are the
    // probe's Los Angeles readings, which the three Pacific-zone sections
    // (the Phlox key, the YEngine key alone and both keys) must equal; the
    // UTC values are the probe's UTC readings, which the unknown section
    // must equal.
    private static readonly (string Name, DateTimeOffset Instant, float Value)[] PacificCases =
    {
        ("w1", new DateTimeOffset(2026, 3, 8, 9, 59, 59, TimeSpan.Zero), 7199f),
        ("w2", new DateTimeOffset(2026, 3, 8, 10, 0, 0, TimeSpan.Zero), 10800f),
        ("w3", new DateTimeOffset(2026, 11, 1, 8, 59, 59, TimeSpan.Zero), 7199f),
        ("w4", new DateTimeOffset(2026, 11, 1, 9, 0, 0, TimeSpan.Zero), 3600f),
        ("w5", new DateTimeOffset(2026, 11, 1, 9, 59, 59, TimeSpan.Zero), 7199f),
        ("w6", new DateTimeOffset(2026, 1, 15, 19, 30, 45, 500, TimeSpan.Zero), 41445f),
        ("w7", new DateTimeOffset(2026, 7, 15, 19, 30, 45, TimeSpan.Zero), 45045f),
        ("w8", new DateTimeOffset(2026, 7, 15, 7, 0, 0, TimeSpan.Zero), 0f),
        ("w9", new DateTimeOffset(2026, 7, 15, 6, 59, 59, 999, TimeSpan.Zero), 86399f),
        ("w10", new DateTimeOffset(2026, 3, 8, 9, 59, 59, 750, TimeSpan.Zero), 7199f),
    };

    private static readonly (string Name, DateTimeOffset Instant, float Value)[] UtcCases =
    {
        ("w1", new DateTimeOffset(2026, 3, 8, 9, 59, 59, TimeSpan.Zero), 35999f),
        ("w2", new DateTimeOffset(2026, 3, 8, 10, 0, 0, TimeSpan.Zero), 36000f),
        ("w3", new DateTimeOffset(2026, 11, 1, 8, 59, 59, TimeSpan.Zero), 32399f),
        ("w4", new DateTimeOffset(2026, 11, 1, 9, 0, 0, TimeSpan.Zero), 32400f),
        ("w5", new DateTimeOffset(2026, 11, 1, 9, 59, 59, TimeSpan.Zero), 35999f),
        ("w6", new DateTimeOffset(2026, 1, 15, 19, 30, 45, 500, TimeSpan.Zero), 70245f),
        ("w7", new DateTimeOffset(2026, 7, 15, 19, 30, 45, TimeSpan.Zero), 70245f),
        ("w8", new DateTimeOffset(2026, 7, 15, 7, 0, 0, TimeSpan.Zero), 25200f),
        ("w9", new DateTimeOffset(2026, 7, 15, 6, 59, 59, 999, TimeSpan.Zero), 25199f),
        ("w10", new DateTimeOffset(2026, 3, 8, 9, 59, 59, 750, TimeSpan.Zero), 35999f),
    };

    private static void RunWallSection(
        StringBuilder sb, string section, string? zoneId,
        (string Name, DateTimeOffset Instant, float Value)[] cases, bool yengine,
        string? yengineZoneId = null)
    {
        using var h = TimeHarness(yengine, zoneId, yengineZoneId);
        var part = TimePart(h);
        UUID item = h.RezScriptInto(part, TimeScript);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => CountSaidPrefix(h, "entry ") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the time script never started: " + h.Diagnose(item));

        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(TimeScript))));
        Line(sb, "zone " + (zoneId ?? "none"));
        // Both keys the section set, so the file says which shape it ran: a
        // `zone none` beside a `zone-yengine` id is the pin's second-key shape,
        // and two ids are the precedence shape it resolves between.
        Line(sb, "zone-yengine " + (yengineZoneId ?? "none"));

        foreach (var (name, instant, value) in cases)
        {
            // The pin's seam for "now" (LSLSystemAPI.cs 1886): the fixed
            // instant llGetWallclock reads, per case.
            h.ApiFor(item).WallclockUtcNow = () => instant;
            Drive(h, name);
            if (!tap.PumpUntil(() => CountSaidPrefix(h, name + " ") == 1 && h.RunStateOf(item) == "Waiting", Cap))
                throw new InvalidOperationException($"the {name} drive never said: " + h.Diagnose(item));
            string said = SaidPrefix(h, name + " ");
            float got = ParseExactText(said[(name + " ").Length..]);
            Require(
                FloatBits(got) == FloatBits(value),
                $"{section} at {instant:O}: the script read {F(got)}, the section's zone answers {F(value)}");
            Line(sb, "said 0 " + Hex(Encoding.UTF8.GetBytes(said)));
        }
        if (tap.Queue().Count != 0)
            throw new InvalidOperationException($"{section} left " + tap.Queue().Count + " events queued");
        Line(sb, "queue " + tap.Queue().Count);
    }

    // ── The wall-getters section ───────────────────────────────────────────────

    // The four getters have no seam but llGetWallclock's (the pin reads
    // DateTime.UtcNow directly — LSLSystemAPI.cs 1883-1884, 1913-1914), so
    // the run reads them live and the tool asserts what the pin's own test
    // asserts: the timestamp's shape and its window on the tool's capture,
    // the date against the timestamp's own date part, and the GMT clock and
    // the Unix seconds against the capture's second. The recording holds the
    // five verdicts — "true" or the run fails here — never the clock's
    // values, so the file does not move with the clock (the Q567 local-time
    // precedent). The window each check carries is five seconds: the pump
    // between the tool's capture and the read, as the pin's own tests'
    // window of risk is.
    private static void RunWallGettersSection(StringBuilder sb, bool yengine)
    {
        using var h = TimeHarness(yengine, zoneId: null);
        var part = TimePart(h);
        UUID item = h.RezScriptInto(part, TimeScript);
        var tap = new EventTap(h, item);
        DateTimeOffset before = DateTimeOffset.UtcNow;
        if (!tap.PumpUntil(() => CountSaidPrefix(h, "entry ") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the time script never started: " + h.Diagnose(item));
        DateTimeOffset after = DateTimeOffset.UtcNow;

        var live = h.SaidOn
            .Where(s => s.Channel == 0 && s.Message.StartsWith("live-", StringComparison.Ordinal))
            .Select(s => s.Message)
            .ToArray();
        if (live.Length != 4)
            throw new InvalidOperationException($"the getters run said {live.Length} live lines, not four");
        Require(live[0].StartsWith("live-ts ", StringComparison.Ordinal), "the live lines are out of order");
        Require(live[1].StartsWith("live-date ", StringComparison.Ordinal), "the live lines are out of order");
        Require(live[2].StartsWith("live-gmt ", StringComparison.Ordinal), "the live lines are out of order");
        Require(live[3].StartsWith("live-unix ", StringComparison.Ordinal), "the live lines are out of order");

        // The timestamp's shape: 27 characters, the literals at their
        // positions, six fractional digits (LSLSystemAPI.cs 1884's format).
        string ts = live[0]["live-ts ".Length..];
        Require(ts.Length == 27, $"the timestamp is {ts.Length} characters, not 27: {ts}");
        Require(ts[4] == '-' && ts[7] == '-' && ts[10] == 'T' && ts[13] == ':' && ts[16] == ':'
                && ts[19] == '.' && ts[26] == 'Z',
            $"the timestamp's literals are not the pin's: {ts}");
        for (int i = 0; i < ts.Length; i++)
        {
            if (i is 4 or 7 or 10 or 13 or 16 or 19 or 26) continue;
            Require(char.IsAsciiDigit(ts[i]), $"the timestamp holds a non-digit at {i}: {ts}");
        }

        // The windows on the tool's own capture, either side of the pump.
        bool Parsed(string text, out DateTimeOffset value) =>
            DateTimeOffset.TryParse(
                text, CultureInfo.InvariantCulture, DateTimeStyles.AdjustToUniversal, out value);
        DateTimeOffset tsValue;
        Require(Parsed(ts, out tsValue), $"the timestamp does not parse: {ts}");
        Require(
            (tsValue - before).Duration() <= TimeSpan.FromSeconds(5)
                && (tsValue - after).Duration() <= TimeSpan.FromSeconds(5),
            $"the timestamp {ts} is not the capture's {before:O}..{after:O}");

        // The date agrees with the timestamp's own date part, the two reads
        // having straddled midnight at worst.
        string tsDate = ts[..10];
        Require(
            live[1]["live-date ".Length..] == tsDate
                || live[1]["live-date ".Length..] == tsValue.UtcDateTime.AddDays(-1).ToString("yyyy-MM-dd", CultureInfo.InvariantCulture)
                || live[1]["live-date ".Length..] == tsValue.UtcDateTime.AddDays(1).ToString("yyyy-MM-dd", CultureInfo.InvariantCulture),
            $"the date {live[1]["live-date ".Length..]} does not agree with the timestamp's {tsDate}");

        // The GMT clock: the capture's seconds of the day, in the run's own
        // exact text. The fraction is the clock's to a millisecond; the
        // window carries the straddle.
        double gmt = ParseExactText(live[2]["live-gmt ".Length..]);
        double gmtNow = before.TimeOfDay.TotalSeconds;
        double gmtAfter = after.TimeOfDay.TotalSeconds;
        Require(
            gmt >= Math.Min(gmtNow, gmtAfter) - 5 && gmt <= Math.Max(gmtNow, gmtAfter) + 5,
            $"the GMT clock {gmt} is not the capture's [{gmtNow}, {gmtAfter}]");

        // The Unix seconds: the capture's, wrapped or not (the C# int cast,
        // LSLSystemAPI.cs 1914).
        long unix = long.Parse(live[3]["live-unix ".Length..], CultureInfo.InvariantCulture);
        Require(
            Math.Abs(unix - before.ToUnixTimeSeconds()) <= 5
                && Math.Abs(unix - after.ToUnixTimeSeconds()) <= 5,
            $"the Unix seconds {unix} are not the capture's {before.ToUnixTimeSeconds()}..{after.ToUnixTimeSeconds()}");

        Line(sb, "section wall-getters");
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(TimeScript))));
        Line(sb, "live-ts-shape true");
        Line(sb, "live-ts-window true");
        Line(sb, "live-date-agrees true");
        Line(sb, "live-gmt-window true");
        Line(sb, "live-unix-window true");
        if (tap.Queue().Count != 0)
            throw new InvalidOperationException("the getters run left " + tap.Queue().Count + " events queued");
        Line(sb, "queue " + tap.Queue().Count);
    }

    // ── The float comparison ───────────────────────────────────────────────────

    /// <summary>
    /// The float's bits, which is how this set compares two answers: `==` on
    /// two floats would call a signed zero and its opposite equal and would
    /// let a one-ulp answer pass, and the pin's own readings are compared by
    /// bits — the Q510 probe (`tools/time-oracle`) printed
    /// `BitConverter.SingleToInt32Bits` for
    /// every value it measured, and `runtime.rs`'s test holds those patterns.
    /// </summary>
    private static int FloatBits(float value) => BitConverter.SingleToInt32Bits(value);

    // ── The exact text's parse ─────────────────────────────────────────────────

    /// <summary>
    /// The LSL F() text back to the float: "+&lt;significand&gt;p&lt;exp&gt;"
    /// is the significand times two to the exp, "+0"/"-0" the signed zero,
    /// "nan" and "+inf"/"-inf" the specials. Every step is exact — the
    /// significand is an integer below 2^24 and the power of two scales
    /// without loss — so the parse never rounds what the script said.
    /// </summary>
    private static float ParseExactText(string text)
    {
        Require(text.Length > 0, "the exact text is empty");
        if (text == "nan") return float.NaN;
        bool negative = text[0] == '-';
        string body = negative || text[0] == '+' ? text[1..] : text;
        Require(body.Length > 0, $"the exact text has no significand: {text}");
        if (body == "0") return negative ? -0.0f : 0.0f;
        Require(body == "inf" || body.Contains('p'), $"the exact text is malformed: {text}");
        if (body == "inf") return negative ? float.NegativeInfinity : float.PositiveInfinity;
        int p = body.IndexOf('p');
        double significand = double.Parse(body[..p], CultureInfo.InvariantCulture);
        int exp = int.Parse(body[(p + 1)..], CultureInfo.InvariantCulture);
        float value = (float)(significand * Math.Pow(2.0, exp));
        return negative ? -value : value;
    }
}