// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// simulator.txt: Q545's recording (P4.G22.2, simulator version, memory, stats
// and console) — the five functions `osGetRegionStats`, `osGetSimulatorVersion`,
// `osGetSimulatorMemory`, `osGetSimulatorMemoryKB` and `osConsoleCommand`,
// whose pin bodies are `LSLSystemAPI.cs` 11796-11803, 11806-11810,
// 11846-11852, 11855-11862 and 13133-13139 at Pin10 7dbaf74dd6, over
// `Util.GetPhysicalMemUse` (`Util.cs` 3669-3673), `Scene.GetSimulatorVersion`
// (`Scene.cs` 1394-1397), `ScenePermissions.CanRunConsoleCommand`
// (`Scene.Permissions.cs` 850-862) and the reporter's `LastReportedSimStats`
// array (`SimStatsReporter.cs` 72 and 123). Thirteen sections, one harness
// each:
//
// - shipped-stats, shipped-version, shipped-memory, shipped-memory-kb and
//   shipped-console: the shipped stance — no `[OSSL]` key at all, the gate's
//   own `VeryLow` maximum (`OsslGate.cs` 133-142) — with each function's own
//   script, so each refusal text is recorded beside the level the pin's body
//   names: Moderate for the stats and the two memory calls, High for the
//   version, Severe for the console (`osslDefaultEnable.ini` gives the three
//   memory and stats calls estate forms at 141-143, `true` to the version at
//   166 and `false` to the console at 223, and the harness loads none of
//   them). Every script says "before" and dies on its call, the gate's
//   threat-level text in the stop.
// - allow-line: the per-function lines, both ways, at the shipped maximum —
//   `Allow_osGetSimulatorVersion = true` lets that call answer (the scene's
//   own version, which the script proves non-empty) and
//   `Allow_osGetRegionStats = false` refuses the next with
//   `{function} disabled in region configuration` (`OsslGate.cs` 213-215).
// - console-disabled: the shipped ini's own console line, `false`, so the
//   row's named refusal — the console command's — is recorded under the line
//   that produces it, beside the threat-level refusal above.
// - threats: `OSFunctionThreatLevel = Severe`, the ceiling over all five, and
//   the row's whole happy path in one run: the stats list's length, the
//   version text, both memory readings and the console's answer. The
//   readings are the harness process's own and move, so none is recorded:
//   the script says them, this file parses each against its own
//   `Util.GetPhysicalMemUse()` bracketed across the run and records the
//   verdicts (`true` each, as the wallclock sections' do), and the version
//   rides the `<version>` token Q460's `llGetEnv` recording settled —
//   required equal to the scene's own `GetSimulatorVersion()` here, and to
//   Ferroan's bare `Ferroan <version>` text on the replay side. The console's
//   answer of 1 is the pin's run on the harness's own console:
//   `MainConsole.Instance` is the test fake `SceneHelpers.SetupScene` installs
//   for every scene (`SceneHelpers.cs` 144), whose `RunCommand` is a no-op
//   (`MockConsole.cs`), and `CanRunConsoleCommand` answers true with no
//   handler subscribed (`Scene.Permissions.cs` 850-862) — both required here,
//   so the 1 is read as the fake's no-op run and not as a command that did
//   something. Ferroan holds no console at all and runs nothing; the answer
//   both sides give is the recorded 1. The stats
//   length is the untouched array's: the harness scene is never active, so
//   the heartbeat returns at once (`SimStatsReporter.cs` 248-251) and the
//   field keeps its forty-one `ViewerArraySize` zeros (123); `active` is
//   recorded and required false in the three sections that read the array.
// - stats: the same untouched array as a list — the row's "list layout of
//   the stats" — every one of the forty-one floats said through the exact
//   `F`, beside the length. `stats-reported` is the same script on the array
//   a published beat leaves, installed by reflection over
//   `lastReportedSimStats` the way Q459's region-identity recording does
//   (`InstallReportedStats`), so a wrong index, a dropped element or a
//   reordered slot reads differently on both sides.
// - switch-off-scene and switch-off-pure: the master switch off, one script
//   per gate path — the stats call dies in the generated arm's master-switch
//   test before the frame is asked, the memory call in the body's own
//   `OsslCheck` — both with the bare `Check()`'s text, "OSSL Permission
//   Error: All unsafe OSSL funtions disabled", the upstream typo and all
//   (`OsslGate.cs` 115-119), the switch tested first (121-123).
// - console-body: the console's `true` line at the shipped maximum, so the
//   call reaches the pin's console branch and answers 1, said between
//   "before" and "after": the row's console, allowed, running nothing on the
//   harness's no-op fake.
//
// The lines read: `pin <revision>` and `constant viewer-array-size <n>` as
// the region-identity recording writes them; then per section `section <name>`,
// `engine <name>`, the `ossl <key> = <value>` lines the harness ran under (or
// `ossl (shipped)`), `active <true|false>` where the stats array's state is
// what an answer turns on, `script <sha256>`, `asset <uuid>` — one key per
// section for the loader's bytecode cache, as the grid-info recording does —
// then either the run's `said`/`state`/`status`/`on-run-queue`/`queue` lines
// (`WriteGridRun`, as grid-info's sections are written) for the sections whose
// answers are deterministic, or the verdict lines above with `state` and
// `queue` for `threats`, whose says carry the process's own readings.
//
// The Rust compare in
// `crates/ferroan-scene/src/frame/tests/simulator_replay.rs` replays every
// section through the region-start path — the entry the production region
// start runs (D39) — and re-applies the threats section's verdict rules to
// the replay process's own readings; the row's oracle clause names the list
// layout, the console refusal and the memory types, and the values themselves
// are compared nowhere.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class SimulatorSet : RecordingSet
    {
        public override string Name => "simulator";

        public override string Record(string revision, bool yengine) => RunSimulator(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("simulator-stats-refused.lsl", SimulatorStatsRefusedScript),
                ("simulator-version-refused.lsl", SimulatorVersionRefusedScript),
                ("simulator-memory-refused.lsl", SimulatorMemoryRefusedScript),
                ("simulator-memory-kb-refused.lsl", SimulatorMemoryKbRefusedScript),
                ("simulator-console-refused.lsl", SimulatorConsoleRefusedScript),
                ("simulator-allow.lsl", SimulatorAllowScript),
                ("simulator-threats.lsl", SimulatorThreatsScript),
                ("simulator-stats.lsl", SimulatorStatsScript),
                ("simulator-console-body.lsl", SimulatorConsoleBodyScript),
            };
    }

    // ── The scripts (Q545, P4.G22.2) ─────────────────────────────────────────

    // The five refusal scripts: "before", then the one call the section
    // refuses. The gated call's say never rides, the script stopped on it.
    private const string SimulatorStatsRefusedScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        llSay(0, \"stats=[\" + (string)llGetListLength(osGetRegionStats()) + \"]\");\n"
        + "    }\n}\n";

    private const string SimulatorVersionRefusedScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        llSay(0, \"version=[\" + osGetSimulatorVersion() + \"]\");\n"
        + "    }\n}\n";

    private const string SimulatorMemoryRefusedScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        llSay(0, \"mem=[\" + (string)osGetSimulatorMemory() + \"]\");\n"
        + "    }\n}\n";

    private const string SimulatorMemoryKbRefusedScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        llSay(0, \"memkb=[\" + (string)osGetSimulatorMemoryKB() + \"]\");\n"
        + "    }\n}\n";

    // The console's script, said for both the threat-level refusal and the
    // `false` line's: one call, one say line that never rides.
    private const string SimulatorConsoleRefusedScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        llSay(0, \"cmd=[\" + (string)osConsoleCommand(\"q545-noop\") + \"]\");\n"
        + "    }\n}\n";

    // The allow-line script: the allowed version call's proof line — the
    // text itself rides the threats section's token, this line only says the
    // call answered — then the refused stats call, which stops the script.
    // The proof line's comparison carries the `(string)` cast every bool
    // concatenation in the other sets carries (`Aes.cs` 105, `Rez.cs` 288):
    // Phlox's compiler takes no bare bool in a string `+`, and a script that
    // fails to compile never loads — the run then reads `interpreter=none`,
    // `allScripts=0` with the inventory item present.
    private const string SimulatorAllowScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        llSay(0, \"version-ok=[\" + (string)(osGetSimulatorVersion() != \"\") + \"]\");\n"
        + "        llSay(0, \"stats=[\" + (string)llGetListLength(osGetRegionStats()) + \"]\");\n"
        + "    }\n}\n";

    // The threats script: the row's whole happy path in the order the row
    // names its oracle — the list, the version, the two memories, the
    // console. Every reading is the process's own at its call.
    private const string SimulatorThreatsScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"stats-len \" + (string)llGetListLength(osGetRegionStats()));\n"
        + "        llSay(0, \"version \" + osGetSimulatorVersion());\n"
        + "        llSay(0, \"mem \" + (string)osGetSimulatorMemory());\n"
        + "        llSay(0, \"memkb \" + (string)osGetSimulatorMemoryKB());\n"
        + "        llSay(0, \"cmd \" + (string)osConsoleCommand(\"q545-noop\"));\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n}\n";

    // The stats list, element for element through the exact `F`, the length
    // first and "done" last: forty-three lines, every one of them a number
    // both sides' arrays hold exactly — the untouched zeros or the
    // reflection-installed `i + 0.5f` — so the bytes compare.
    private const string SimulatorStatsScript =
        ExactText
        + "default\n{\n    state_entry()\n    {\n"
        + "        list stats = osGetRegionStats();\n"
        + "        integer n = llGetListLength(stats);\n"
        + "        llSay(0, \"stats-len \" + (string)n);\n"
        + "        integer i = 0;\n"
        + "        for (i = 0; i < n; i = i + 1)\n"
        + "            llSay(0, \"stats-\" + (string)i + \" \" + F(llList2Float(stats, i)));\n"
        + "        llSay(0, \"done\");\n"
        + "    }\n}\n";

    // The console's allowed run: the answer between "before" and "after",
    // every line said — the call reached the pin's console branch and ran
    // nothing on it, the harness's console being the no-op test fake.
    private const string SimulatorConsoleBodyScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        llSay(0, \"cmd=[\" + (string)osConsoleCommand(\"q545-noop\") + \"]\");\n"
        + "        llSay(0, \"after\");\n"
        + "    }\n}\n";

    // The thirteen asset keys, one per section: the loader's bytecode cache
    // is keyed on it, so a section that rezzed on an earlier section's key
    // would start the earlier section's compiled script and never see its
    // own source (the reason `CreationAssetPrefix` and `GridInfoAssetPrefix`
    // exist), and a gate's stop shout names its own section's key.
    private const string SimulatorAssetPrefix = "00000000-0000-0000-0000-00000545";

    private static UUID SimulatorAsset(int section) =>
        new(SimulatorAssetPrefix + section.ToString("D4", CultureInfo.InvariantCulture));

    // The memory verdicts' slack: the readings bracket the run, and a working
    // set moves under the host's own load — GC, the compiler's JIT, the other
    // tests on the machine — so the bracket is wide. The verdicts still tell
    // a fabricated figure, a zero and the machine's total memory apart from
    // the process's own; the row's oracle clause compares the values nowhere,
    // so the slack costs the recording nothing. A swapped bytes/KB pair does
    // not read outside the bracket — the pair then holds one number — so the
    // swap's witness is the consistency verdict, whose bound is not this
    // slack: doubling it would swallow the pair's residual, the working set
    // itself, on every host whose working set is under two gibibytes.
    private const long SimulatorMemorySlackBytes = 1024L * 1024 * 1024;

    // The consistency verdict's drift bound: the two memory calls are
    // adjacent lines of one state entry, and the working set moves by the
    // process's own churn between them — 64 MiB is generous for that
    // window and small enough that a bytes/KB swap, whose residual is the
    // working set itself, reads past it on any host that runs this harness.
    private const long SimulatorMemoryDriftBytes = 64L * 1024 * 1024;

    // ── The run ─────────────────────────────────────────────────────────────

    private static string RunSimulator(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "constant viewer-array-size "
            + ((int)StatsIndex.ViewerArraySize).ToString(CultureInfo.InvariantCulture));

        // ── The shipped stance, one section per function: the gate's own
        // VeryLow maximum refuses each at the pin body's level, the text
        // naming the function and its level.
        WriteSimRefusal(sb, yengine, "shipped-stats", SimulatorStatsRefusedScript,
            SimulatorAsset(1), Array.Empty<(string, string, string)>());
        WriteSimRefusal(sb, yengine, "shipped-version", SimulatorVersionRefusedScript,
            SimulatorAsset(2), Array.Empty<(string, string, string)>());
        WriteSimRefusal(sb, yengine, "shipped-memory", SimulatorMemoryRefusedScript,
            SimulatorAsset(3), Array.Empty<(string, string, string)>());
        WriteSimRefusal(sb, yengine, "shipped-memory-kb", SimulatorMemoryKbRefusedScript,
            SimulatorAsset(4), Array.Empty<(string, string, string)>());
        WriteSimRefusal(sb, yengine, "shipped-console", SimulatorConsoleRefusedScript,
            SimulatorAsset(5), Array.Empty<(string, string, string)>());

        // ── The per-function lines, both ways: the version answers under
        // its `true` line and the stats call dies under its `false` one.
        WriteSimRefusal(sb, yengine, "allow-line", SimulatorAllowScript, SimulatorAsset(6),
            new[] { ("OSSL", "Allow_osGetSimulatorVersion", "true"),
                     ("OSSL", "Allow_osGetRegionStats", "false") },
            sayCount: 2);

        // ── The console's own shipped line, `false`: the row's named
        // refusal under the line that produces it.
        WriteSimRefusal(sb, yengine, "console-disabled", SimulatorConsoleRefusedScript,
            SimulatorAsset(7), new[] { ("OSSL", "Allow_osConsoleCommand", "false") });

        RunSimulatorThreats(sb, yengine);
        RunSimulatorStats(sb, yengine, "stats", SimulatorAsset(9), reported: false);
        RunSimulatorStats(sb, yengine, "stats-reported", SimulatorAsset(10), reported: true);

        // ── The master switch off, one section per gate path: the scene
        // call dies in the generated arm's test and the pure call in its
        // body's own `OsslCheck`, both with the bare `Check()`'s text.
        WriteSimRefusal(sb, yengine, "switch-off-scene", SimulatorStatsRefusedScript,
            SimulatorAsset(11), new[] { ("OSSL", "AllowOSFunctions", "false") });
        WriteSimRefusal(sb, yengine, "switch-off-pure", SimulatorMemoryRefusedScript,
            SimulatorAsset(12), new[] { ("OSSL", "AllowOSFunctions", "false") });

        // ── The console allowed: the pin's console branch answers 1 on the
        // no-op fake and runs nothing, every line said.
        using (var h = SimulatorHarness(yengine, ("OSSL", "Allow_osConsoleCommand", "true")))
        {
            Line(sb, "section console-body");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "ossl Allow_osConsoleCommand = true");
            UUID asset = SimulatorAsset(13);
            UUID item = h.RezScript(SimulatorConsoleBodyScript, asset);
            WriteGridRun(sb, h, "console-body", item, SimulatorConsoleBodyScript, asset, 3,
                expectStop: false);
        }

        return sb.ToString();
    }

    /// <summary>
    /// A harness for the simulator sections: the empty `[Chat]` section the
    /// other ossl sets carry and the section's config lines, each an
    /// `(Section, Key, Value)` triple, exactly as the grid-info harness
    /// builds them.
    /// </summary>
    private static SchedulerHarness SimulatorHarness(
        bool yengine, params (string Section, string Key, string Value)[] keys)
    {
        var h = new SchedulerHarness(cfg =>
        {
            cfg.AddConfig("Chat");
            foreach (var (section, key, value) in keys)
            {
                // `AddConfig` throws on a section that already exists (Nini's
                // `ConfigCollection.Add`), so two keys of one section reuse
                // the section, as `GridHarness` does.
                (cfg.Configs[section] ?? cfg.AddConfig(section)).Set(key, value);
            }
        }, withYEngine: yengine);
        RequireEngines(h, yengine);
        return h;
    }

    /// <summary>
    /// One stopping section: the harness under its `[OSSL]` lines (none for
    /// the shipped stance), the script's run stopped by the gate, and the
    /// grid-info run record — the says including the stop's shout, the state,
    /// the status with the refusal in `terminated=`, the run-queue lines.
    /// </summary>
    private static void WriteSimRefusal(
        StringBuilder sb, bool yengine, string section, string script, UUID asset,
        (string Section, string Key, string Value)[] keys, int sayCount = 1)
    {
        using var h = SimulatorHarness(yengine, keys);
        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        if (keys.Length == 0)
        {
            Line(sb, "ossl (shipped)");
        }
        else
        {
            foreach (var (configSection, key, value) in keys)
                Line(sb, "ossl " + key + " = " + value);
        }
        UUID item = h.RezScript(script, asset);
        WriteGridRun(sb, h, section, item, script, asset, sayCount, expectStop: true);
    }

    /// <summary>
    /// The two stats sections: the Moderate ceiling over the untouched array
    /// and over the array a published beat leaves, the same script said
    /// element for element. Both require the scene inactive — the heartbeat
    /// returns at once on an inactive scene (`SimStatsReporter.cs` 248-251) —
    /// and `stats-reported` installs its array by reflection before the run.
    /// </summary>
    private static void RunSimulatorStats(
        StringBuilder sb, bool yengine, string section, UUID asset, bool reported)
    {
        using var h = SimulatorHarness(yengine, ("OSSL", "OSFunctionThreatLevel", "Moderate"));
        Require(!h.Scene.Active,
            "the harness scene is active, so the reporter's timer would republish the array");
        if (reported)
            InstallReportedStats(h);
        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "ossl OSFunctionThreatLevel = Moderate");
        Line(sb, "active false");
        UUID item = h.RezScript(SimulatorStatsScript, asset);
        // Forty-three lines: the length, the forty-one floats and "done".
        WriteGridRun(sb, h, section, item, SimulatorStatsScript, asset, 43, expectStop: false);
    }

    /// <summary>
    /// The threats section: the Severe ceiling over the row's whole happy
    /// path. The five readings are the harness process's own and move, so
    /// none is recorded — the version rides Q460's `<version>` token and the
    /// two memories ride verdicts over a `Util.GetPhysicalMemUse()` bracket
    /// across the run, the console's 1 over the proof that the console it ran
    /// on is the harness's own no-op test fake (`MainConsole.Instance is
    /// MockConsole`, `CanRunConsoleCommand` true with no handler subscribed)
    /// — and the stats length over the untouched array's forty-one zeros.
    /// </summary>
    private static void RunSimulatorThreats(StringBuilder sb, bool yengine)
    {
        using var h = SimulatorHarness(yengine, ("OSSL", "OSFunctionThreatLevel", "Severe"));
        Require(!h.Scene.Active,
            "the harness scene is active, so the reporter's timer would republish the array");
        int viewerArraySize = (int)StatsIndex.ViewerArraySize;
        Line(sb, "section threats");
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "ossl OSFunctionThreatLevel = Severe");
        Line(sb, "active false");

        // The readings' travel across the run, bracketing them.
        long before = Util.GetPhysicalMemUse();
        UUID asset = SimulatorAsset(8);
        UUID item = h.RezScript(SimulatorThreatsScript, asset);
        var tap = new EventTap(h, item);
        Require(
            tap.PumpUntil(() => h.SaidOn.Count >= 6 && h.RunStateOf(item) == "Waiting", Cap),
            "the threats script did not say every line: " + h.Diagnose(item));
        // A fixed window after it, so a line that comes later is read too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        long after = Util.GetPhysicalMemUse();
        Require(h.RunStateOf(item) == "Waiting", "the threats script is " + h.RunStateOf(item));
        Require(h.SaidOn.Count == 6, $"the threats run said {h.SaidOn.Count} lines, not six");
        Require(h.SaidOn.All(s => s.Channel == 0), "the threats script said off channel 0");

        string[] lines = h.SaidOn.Select(s => s.Message).ToArray();
        Require(lines[5] == "done", "the threats run's last line is [" + lines[5] + "]");

        // The stats length: the untouched array's own, forty-one zeros
        // before the first beat (SimStatsReporter.cs 123).
        Require(lines[0].StartsWith("stats-len ", StringComparison.Ordinal),
            "the threats run's first line is [" + lines[0] + "]");
        string lenText = lines[0]["stats-len ".Length..];
        Require(lenText == viewerArraySize.ToString(CultureInfo.InvariantCulture),
            "the stats list holds " + lenText + " elements, the array " + viewerArraySize);
        Line(sb, "stats-len " + lenText);

        // The version: the scene's own text, recorded as the token both
        // sides normalize to (Q460's `llGetEnv` row).
        Require(lines[1].StartsWith("version ", StringComparison.Ordinal),
            "the threats run's version line is [" + lines[1] + "]");
        string version = h.Scene.GetSimulatorVersion();
        Require(lines[1]["version ".Length..] == version,
            "the version answer [" + lines[1]["version ".Length..] + "], the scene holds [" + version + "]");
        Line(sb, "version <version>");

        // The two memories: positive, bracketed by this process's own
        // readings across the run, and consistent with each other — the KB
        // answer is the ceil of the byte answer over 1024, so the two
        // readings of one working set differ by the drift between the two
        // calls and the ceil's kilobyte. A reading at the pin's `int.MaxValue`
        // clamp is the clamp, not a move: `WorkingSet64` past two gibibytes
        // clamps both answers, and the verdicts say so without recording the
        // figure.
        long mem = SimMemoryReading(lines[2], "mem");
        long memkb = SimMemoryReading(lines[3], "memkb");
        Require(mem > 0 && memkb > 0,
            $"the memory readings are not positive: mem={mem}, memkb={memkb}");
        long lo = Math.Min(before, after) - SimulatorMemorySlackBytes;
        long hi = Math.Max(before, after) + SimulatorMemorySlackBytes;
        Require(
            mem == int.MaxValue || (mem >= lo && mem <= hi),
            $"the mem reading {mem} is outside [{lo}, {hi}], the process's own bracket across the run");
        Require(
            memkb == int.MaxValue || (memkb * 1024 >= lo && memkb * 1024 <= hi + 1024),
            $"the memkb reading {memkb} is outside [{lo}, {hi} + the ceil], the process's own bracket");
        Require(
            mem == int.MaxValue || memkb == int.MaxValue
                || Math.Abs(memkb * 1024 - mem) <= SimulatorMemoryDriftBytes + 1024,
            $"the two readings disagree beyond the drift between adjacent calls: mem={mem}, memkb={memkb}");
        Line(sb, "memory-live-positive true");
        Line(sb, "memory-live-bracket true");
        Line(sb, "memory-live-kb-consistent true");

        // The console's answer: 1 with the command run on the console the
        // harness itself holds — the test fake `SceneHelpers.SetupScene`
        // installs for every scene (`SceneHelpers.cs` 144), whose
        // `RunCommand` is a no-op (`MockConsole.cs`) — and no handler
        // subscribed to refuse the caller (`Scene.Permissions.cs` 850-862).
        // Ferroan holds no console at all and runs nothing; the answer both
        // sides give is the recorded 1.
        Require(lines[4].StartsWith("cmd ", StringComparison.Ordinal),
            "the threats run's console line is [" + lines[4] + "]");
        string cmdText = lines[4]["cmd ".Length..];
        Require(cmdText == "1", "the console answered [" + cmdText + "], not 1");
        Require(
            MainConsole.Instance is OpenSim.Framework.Console.MockConsole,
            "the harness holds a console that is not the test fake, so the recorded "
                + "no-op run is not what the command ran on");
        Require(h.Scene.Permissions != null
                && h.Scene.Permissions.CanRunConsoleCommand(h.Prim.OwnerID),
            "the harness scene refuses the console command, so the answer is not the branch's");
        Line(sb, "console-test-fake true");
        Line(sb, "console-can-run true");
        Line(sb, "console-answer " + cmdText);

        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(SimulatorThreatsScript))));
        UUID carried = h.Prim.Inventory.GetInventoryItem(item)?.AssetID ?? UUID.Zero;
        Require(carried == asset, $"the item's asset is {carried}, not this section's {asset}");
        Line(sb, "asset " + carried.ToString());
        Line(sb, "state " + h.RunStateOf(item));
        Line(sb, "queue " + tap.Queue().Count);
    }

    /// <summary>One threats memory line's reading, after its key.</summary>
    private static long SimMemoryReading(string line, string key)
    {
        Require(line.StartsWith(key + " ", StringComparison.Ordinal),
            "the threats run's " + key + " line is [" + line + "]");
        Require(long.TryParse(line[(key + " ").Length..], out long value),
            "the " + key + " reading [" + line[(key + " ").Length..] + "] is not a number");
        return value;
    }
}