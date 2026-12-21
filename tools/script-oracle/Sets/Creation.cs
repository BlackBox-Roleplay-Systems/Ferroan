// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// creation.txt: Q546's recording (P4.G23.1, Creation stamps and Pacific wall
// clock), seven sections.
//
// - default: the shipped stance, no `[OSSL]` key at all, so the gate's threat
//   maximum is its own default `VeryLow` (OsslGate.cs 93-107) and the three
//   creation stamps — `OsslCheck(TlLow, ...)` in each body (LSLSystemAPI.cs
//   11938, 11945, 11952) — are refused and the script stops. This is the
//   stage-2 plan's "an `os*` row records the shipped `[OSSL]` first". The
//   section installs the `stamps` section's stamp and id anyway, so a refusal
//   that came from a region with nothing to answer instead of from the gate
//   would say something else and fail.
// - stamps: `OSFunctionThreatLevel = Low` lets them through, on a region whose
//   stored settings carry a stamp and an id. The three answers are the pin's
//   own text: `RegionSettings.LoadedCreationDate` and `.LoadedCreationTime`
//   render `new DateTime(1970, 1, 1) + new TimeSpan(0, 0,
//   LoadedCreationDateTime)` under en-US (RegionSettings.cs 432-450), and
//   `.LoadedCreationID` is the stored string (452-457). The section records the
//   stamp and the id it set, so the replay's own constants are tied to it.
// - nostamps: the same configuration on a region with no stamps, the state a
//   region whose store gave no row is in — the C# field initializers, 0 and
//   null, which render the epoch's long date and long time and the empty id.
// - allow-line: the per-function `Allow_` line, both ways.
//   `Allow_osLoadedCreationID = true` allows that call whatever the threat
//   level, and `Allow_osLoadedCreationDate = false` refuses the next one with
//   `{function} disabled in region configuration` (OsslGate.cs 213-215), so a
//   binding that ignored the line, or read the wrong function's line, fails.
//   It runs on the `stamps` section's stamp and id, so the allowed call's line
//   carries the stored id and not the empty string a region with nothing would
//   answer.
//   The shipped line for all three is an estate form
//   (osslDefaultEnable.ini 119-121, which expand to `ESTATE_MANAGER,
//   ESTATE_OWNER` because `osslParcelOG` is empty at 63); Ferroan's gate ships
//   `NoWorld`, which grants no role token, so the accepted-estate-owner half of
//   the plan's rule waits for the Phase 5 estate data and docs/found/Q546.md
//   records it. `true` and `false` are the two the gate reads without a world.
// - wallclock: `osGetPSTWallclock` is ungated (LSLSystemAPI.cs 14144-14148
//   reaches neither the gate nor a helper that does), so it answers under the
//   shipped stance where the stamps are refused. The live reading is the host
//   clock's and no file can hold it, so the section records the three verdicts
//   the run establishes and the conversion at fixed instants instead: the
//   zone the pin's `FindPst` resolved (14135-14141), its base offset and its
//   daylight support, and twenty-five instants — both 2026 transitions' both
//   sides, the ambiguous fall-back hour's two instants, the day boundary, and
//   2007 (the first year of the rule), 2025 and 2027 — each rendered by
//   `TimeZoneInfo.ConvertTime(instant, zone).TimeOfDay.TotalSeconds`, the pin's
//   own expression at the pin's own runtime. A script cannot ask the function
//   at a fixed instant — it takes no argument — so the fixed-clock half of the
//   row's oracle is the conversion at fixed instants, and the live half is the
//   function's own. `crates/ferroan-scene/src/frame/tests/creation_replay.rs`
//   replays every section and every case.
// - switch-off-stamps: the master switch off (`[OSSL] AllowOSFunctions =
//   false`), on the `stamps` section's stamp and id. The pin's
//   `Check(level, function, world, host, item)` tests the master switch
//   first (OsslGate.cs 121-123), so the first stamp call dies with the bare
//   `Check()`'s text — "OSSL Permission Error: All unsafe OSSL funtions
//   disabled", the upstream typo and all (OsslGate.cs 115-119) — before any
//   per-function test, the stop the review round's `gate=none` marker key
//   must not reach: Q530's inertia gate section carries the same kill for
//   `osGetInertiaData`, and this section carries it for this row's own
//   stamps beside the wall clock's answer below.
// - switch-off-wallclock: the same stance, and `osGetPSTWallclock` answers —
//   its body reaches neither the gate nor a helper that does, the plan row's
//   gate column reading "no `OsslCheck`". The same three verdicts the
//   `wallclock` section holds where the clock's value would be, so a binding
//   that gated it, or gated it at the wrong level, says nothing here and the
//   replay fails; this is the pin's side of the stance the review round's
//   FIX named: under `AllowOSFunctions = false` Ferroan killed the script
//   with the generated arm's master-switch test where the pin answered.
//
// The scripts are creation-gated.lsl, creation-stamps.lsl, creation-allow.lsl
// and creation-wall.lsl, and creation-cases.txt names the stamp cases and the
// wall-clock instants. Each section rez's with its own asset key and records it
// on its `asset` line; why one key per section and not one per set is at
// `CreationAssetPrefix`.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class CreationSet : RecordingSet
    {
        public override string Name => "creation";

        public override string Record(string revision, bool yengine) => RunCreation(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("creation-gated.lsl", CreationGatedScript),
                ("creation-stamps.lsl", CreationStampsScript),
                ("creation-allow.lsl", CreationAllowScript),
                ("creation-wall.lsl", CreationWallScript),
                ("creation-cases.txt", CreationCasesText()),
            };
    }

    // ── The scripts ──────────────────────────────────────────────────────────

    // The shipped stance: the wall clock is not in this script, and the first
    // stamp call is the gate's. "before" is said first so the recording carries
    // a line that did run beside the stop.
    private const string CreationGatedScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        string d = osLoadedCreationDate();\n"
        + "        llSay(0, \"after \" + d);\n"
        + "    }\n}\n";

    // The three stamps, in the order the plan's table lists them. Each line is
    // the pin's own text for that stamp, so a formatting difference — the
    // minute against the second, a local conversion, a different culture —
    // reads as different bytes.
    private static readonly (string Name, string Expr)[] CreationStampCases =
    {
        ("date", "osLoadedCreationDate()"),
        ("time", "osLoadedCreationTime()"),
        ("id", "osLoadedCreationID()"),
    };

    private const string CreationStampsScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"date \" + osLoadedCreationDate());\n"
        + "        llSay(0, \"time \" + osLoadedCreationTime());\n"
        + "        llSay(0, \"id \" + osLoadedCreationID());\n"
        + "    }\n}\n";

    // The per-function line both ways: the id is allowed by `true` whatever the
    // threat level, and the date is refused by `false`.
    private const string CreationAllowScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"id \" + osLoadedCreationID());\n"
        + "        string d = osLoadedCreationDate();\n"
        + "        llSay(0, \"after \" + d);\n"
        + "    }\n}\n";

    // The live reading. `(string)` says six decimals, which is all the verdicts
    // below need; the exact text of a float is the fixed-instant table's, and
    // that table is the pin's own conversion, not a script's answer.
    private const string CreationWallScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"pst \" + (string)osGetPSTWallclock());\n"
        + "    }\n}\n";

    // ── The fixed instants ───────────────────────────────────────────────────

    // The epoch the pin's stamp arithmetic starts from, and the conversion the
    // wall clock answers. `PacificAt` is `LSLSystemAPI.cs` 14147's expression
    // with the clock fixed to the instant.
    private static readonly DateTime CreationEpoch = new(1970, 1, 1, 0, 0, 0, DateTimeKind.Utc);

    /// <summary>
    /// The twenty-five instants the wall clock is rendered at: both 2026
    /// transitions' both sides, the ambiguous fall-back hour's two instants,
    /// the day boundary, and 2007 (the first year of the rule the pin's zone
    /// carries from), 2025 and 2027. Every one is 2007 or later, the era
    /// `osGetPSTWallclock` can observe, because it reads the present.
    /// </summary>
    private static readonly (string Name, int Year, int Month, int Day, int Hour, int Minute, int Second)[]
        CreationWallCases =
    {
        ("2007-spring-before", 2007, 3, 11, 9, 59, 59),
        ("2007-spring-at", 2007, 3, 11, 10, 0, 0),
        ("2007-fall-before", 2007, 11, 4, 8, 59, 59),
        ("2007-fall-at", 2007, 11, 4, 9, 0, 0),
        ("2025-winter", 2025, 1, 15, 18, 0, 0),
        ("2025-spring-before", 2025, 3, 9, 9, 59, 59),
        ("2025-spring-at", 2025, 3, 9, 10, 0, 0),
        ("2025-summer", 2025, 7, 15, 18, 0, 0),
        ("2025-fall-before", 2025, 11, 2, 8, 59, 59),
        ("2025-fall-at", 2025, 11, 2, 9, 0, 0),
        ("2026-winter", 2026, 1, 15, 18, 0, 0),
        ("2026-spring-before", 2026, 3, 8, 9, 59, 59),
        ("2026-spring-at", 2026, 3, 8, 10, 0, 0),
        ("2026-spring-after", 2026, 3, 8, 10, 0, 1),
        ("2026-midnight-before", 2026, 6, 1, 6, 59, 59),
        ("2026-midnight", 2026, 6, 1, 7, 0, 0),
        ("2026-summer", 2026, 7, 15, 18, 0, 0),
        ("2026-fall-ambiguous-before", 2026, 11, 1, 8, 30, 0),
        ("2026-fall-before", 2026, 11, 1, 8, 59, 59),
        ("2026-fall-at", 2026, 11, 1, 9, 0, 0),
        ("2026-fall-ambiguous-after", 2026, 11, 1, 9, 30, 0),
        ("2026-year-before", 2026, 12, 31, 7, 59, 59),
        ("2027-winter", 2027, 1, 15, 18, 0, 0),
        ("2027-spring-before", 2027, 3, 14, 9, 59, 59),
        ("2027-spring-at", 2027, 3, 14, 10, 0, 0),
    };

    // The stamp and the id the `stamps` section sets, and the two the
    // `nostamps` section leaves. The recorded lines tie the replay's own
    // constants to them.
    private const int CreationStampSeconds = 1767272709; // 2026-01-01T13:05:09Z
    private const string CreationStampId = "00000000-0000-0000-0000-000005460546";

    // The asset each section rez's with (Q418, for the same reason as
    // KillAsset: the gate's stop carries it). A refusal's shout names the
    // script's own asset key, so a fixed non-zero one proves the shout carries
    // this run's id and not a constant, and the replay's own item carries the
    // key its section recorded.
    //
    // One asset per section and not one for the set, which is the repo's
    // convention (Aes.cs 58-60, LocalTime.cs 52-63) and not a taste: the
    // loader's bytecode cache is a file keyed on the asset id
    // (PhloxScriptLoader.cs 531, 622-624 `GetCachePath(assetId)`) under a
    // folder every harness of this assembly shares (SchedulerHarness.cs
    // 160-227, `BytecodeDirForCaller`), and `PerformLoad` tries that cache
    // before it compiles (531). Two sections on one asset would therefore have
    // the second start the first's compiled script and never see its own
    // source — which is exactly what the first generate run recorded, the
    // `stamps` section answering `creation-gated.lsl`'s two lines under the
    // `stamps` stamp. `stamps` and `nostamps` share a source and take
    // different assets for that reason.
    private const string CreationAssetPrefix = "00000000-0000-0000-0000-00000546";

    private static UUID CreationAsset(int section) =>
        new(CreationAssetPrefix + section.ToString("D4", CultureInfo.InvariantCulture));

    // ── The run ──────────────────────────────────────────────────────────────

    private static string RunCreation(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        // The zone the pin's `FindPst` resolves on this host, and the local
        // zone the harness pins. The wall clock's verdicts read both: the
        // first is what the conversion answers and the second is what a
        // binding that read the host clock instead would answer, which the
        // `not-local` verdict tells apart.
        TimeZoneInfo pst = FindPst();
        Require(
            pst != null,
            "the host resolves neither Pacific Standard Time nor America/Los_Angeles, so the pin's own zone is null and its wall clock would answer the host's local reading");
        Require(
            !string.Equals(TimeZoneInfo.Local.Id, pst.Id, StringComparison.Ordinal),
            "the harness zone is " + TimeZoneInfo.Local.Id + ", the same as the pin's wall-clock zone, so the not-local verdict proves nothing");

        RunCreationSection(
            sb, yengine, "default", null, CreationStampSeconds, CreationGatedScript, CreationAsset(1),
            expectStop: true, CreationStampId);
        RunCreationSection(
            sb, yengine, "stamps", "Low", CreationStampSeconds, CreationStampsScript, CreationAsset(2),
            expectStop: false, CreationStampId);
        RunCreationSection(
            sb, yengine, "nostamps", "Low", null, CreationStampsScript, CreationAsset(3), expectStop: false, null);
        RunCreationAllow(sb, yengine);
        RunCreationWallclock(sb, yengine, pst);
        RunCreationSwitchOffStamps(sb, yengine);
        RunCreationSwitchOffWallclock(sb, yengine, pst);
        return sb.ToString();
    }

    /// <summary>
    /// The pin's `FindPst` (`LSLSystemAPI.cs` 14136-14141): the first of the
    /// two ids that resolves, or null.
    /// </summary>
    private static TimeZoneInfo FindPst()
    {
        foreach (string id in new[] { "Pacific Standard Time", "America/Los_Angeles" })
            try { return TimeZoneInfo.FindSystemTimeZoneById(id); } catch (Exception) { }
        return null;
    }

    /// <summary>
    /// One gated section: a harness with the section's `[OSSL]` keys, the
    /// script's part, and the run's lines. <paramref name="threatLevel"/> is
    /// the section's `OSFunctionThreatLevel`, null for the shipped stance;
    /// <paramref name="stamp"/> and <paramref name="id"/> are the stored
    /// creation stamp and id, both null leaving the region's own;
    /// <paramref name="asset"/> is this section's own key, one per section and
    /// not one per set, for the reason at <see cref="CreationAssetPrefix"/>.
    /// </summary>
    private static void RunCreationSection(
        StringBuilder sb,
        bool yengine,
        string section,
        string threatLevel,
        int? stamp,
        string script,
        UUID asset,
        bool expectStop,
        string id = null)
    {
        using var h = new SchedulerHarness(
            cfg =>
            {
                if (threatLevel != null)
                    cfg.AddConfig("OSSL").Set("OSFunctionThreatLevel", threatLevel);
            },
            withYEngine: yengine);
        RequireEngines(h, yengine);
        RegionSettings settings = h.Scene.RegionInfo?.RegionSettings;
        Require(settings != null, "the test scene has no RegionInfo.RegionSettings to carry the stamps");
        if (stamp != null)
        {
            settings.LoadedCreationDateTime = stamp.Value;
            settings.LoadedCreationID = id;
        }
        else
        {
            // A region whose store gave no row: the C# field initializers
            // (RegionSettings.cs 425 and 452), which is what the pin answers
            // for a region without stamps.
            Require(
                settings.LoadedCreationDateTime == 0 && string.IsNullOrEmpty(settings.LoadedCreationID),
                $"the no-stamps scene already carries a stamp ({settings.LoadedCreationDateTime}) or an id, so it is not the region without stamps the row names");
        }

        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "ossl " + (threatLevel == null ? "(shipped)" : "OSFunctionThreatLevel = " + threatLevel));
        if (stamp != null)
        {
            Line(sb, "stamp-datetime " + stamp.Value.ToString(CultureInfo.InvariantCulture));
            Line(sb, "stamp-id " + id);
        }
        else
        {
            Line(sb, "stamp-datetime 0");
            Line(sb, "stamp-id ");
        }

        UUID item = h.RezScript(script, asset);
        WriteRun(sb, h, item, script, asset, expectStop);
    }

    /// <summary>
    /// The per-function line section: `Allow_osLoadedCreationID = true` allows
    /// that call and `Allow_osLoadedCreationDate = false` refuses the next, so
    /// the run says the stored id's line and stops on the date's. The stamp and
    /// the id are the `stamps` section's, so the allowed call answers a value a
    /// binding that always answered the empty string could not.
    /// </summary>
    private static void RunCreationAllow(StringBuilder sb, bool yengine)
    {
        using var h = new SchedulerHarness(
            cfg =>
            {
                // `IConfig.Set` answers nothing, so the two lines are two
                // statements and not one chain.
                var ossl = cfg.AddConfig("OSSL");
                ossl.Set("Allow_osLoadedCreationID", "true");
                ossl.Set("Allow_osLoadedCreationDate", "false");
            },
            withYEngine: yengine);
        RequireEngines(h, yengine);
        RegionSettings settings = h.Scene.RegionInfo?.RegionSettings;
        Require(settings != null, "the test scene has no RegionInfo.RegionSettings to carry the stamps");
        settings.LoadedCreationDateTime = CreationStampSeconds;
        settings.LoadedCreationID = CreationStampId;
        Line(sb, "section allow-line");
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "ossl Allow_osLoadedCreationID = true");
        Line(sb, "ossl Allow_osLoadedCreationDate = false");
        Line(sb, "stamp-datetime " + CreationStampSeconds.ToString(CultureInfo.InvariantCulture));
        Line(sb, "stamp-id " + CreationStampId);
        UUID asset = CreationAsset(4);
        UUID item = h.RezScript(CreationAllowScript, asset);
        WriteRun(sb, h, item, CreationAllowScript, asset, expectStop: true);
    }

    /// <summary>
    /// One script's run: pump until it said its last line and waits, or until
    /// the gate stopped it, and write the says, the stop, the state and the
    /// queue. A run that neither settles nor stops fails, and so does one that
    /// settles when the section expects a stop.
    /// </summary>
    private static void WriteRun(
        StringBuilder sb, SchedulerHarness h, UUID item, string script, UUID asset, bool expectStop)
    {
        var tap = new EventTap(h, item);
        bool stopped = tap.PumpUntil(() => h.RunStateOf(item) == "Killed", Cap);
        if (expectStop)
        {
            Require(stopped, "the script was not stopped by the gate: " + h.Diagnose(item));
        }
        else
        {
            Require(
                tap.PumpUntil(() => h.SaidOn.Count >= 3 && h.RunStateOf(item) == "Waiting", Cap),
                "the stamp script did not say every case: " + h.Diagnose(item));
        }
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        string status = h.StatusOf(item);
        if (expectStop)
        {
            Require(
                status.Contains("RunState=Killed") && status.Contains("GeneralEnable=False"),
                "the stopped script's status is " + status);
            Require(!h.IsOnRunQueue(item), "the stopped script is still on the run queue");
        }
        else
        {
            Require(
                h.RunStateOf(item) == "Waiting",
                "the stamp script is " + h.RunStateOf(item) + ", not Waiting");
        }
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        // The asset the run rez's with, which a gate's stop shout names. The
        // replay carries the same key on its own item, so the two shouts are
        // compared as bytes and not as a shape. The item carries the key, so
        // the line is the item's own and not one written beside the run.
        UUID carried = h.Prim.Inventory.GetInventoryItem(item)?.AssetID ?? UUID.Zero;
        Require(carried == asset, $"the item's asset is {carried}, not this section's {asset}");
        Line(sb, "asset " + carried.ToString());
        foreach (var (channel, message) in h.SaidOn)
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        Line(sb, "state " + h.RunStateOf(item));
        Line(sb, "status " + status);
        Line(sb, "on-run-queue " + (h.IsOnRunQueue(item) ? "true" : "false"));
        Line(sb, "queue " + tap.Queue().Count);
    }

    /// <summary>
    /// The wall-clock section: the live reading's three verdicts and the
    /// conversion at the twenty-five fixed instants. No `[OSSL]` key, the
    /// shipped stance the stamps are refused under, which is what proves the
    /// call is ungated.
    /// </summary>
    private static void RunCreationWallclock(StringBuilder sb, bool yengine, TimeZoneInfo pst)
    {
        using var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        Line(sb, "section wallclock");
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "ossl (shipped)");
        Line(sb, "wallclock-zone " + pst.Id);
        Line(sb, "wallclock-base-offset " + CreationSeconds(pst.BaseUtcOffset));
        Line(sb, "wallclock-dst " + (pst.SupportsDaylightSavingTime ? "true" : "false"));

        // The clock's travel across the run, bracketing the reading.
        double before = PacificSeconds(pst, DateTime.UtcNow);
        UUID asset = CreationAsset(5);
        UUID item = h.RezScript(CreationWallScript, asset);
        var tap = new EventTap(h, item);
        Require(
            tap.PumpUntil(() => h.SaidOn.Count >= 1 && h.RunStateOf(item) == "Waiting", Cap),
            "the wall-clock script did not say its reading: " + h.Diagnose(item));
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        double after = PacificSeconds(pst, DateTime.UtcNow);
        Require(h.RunStateOf(item) == "Waiting", "the wall-clock script is " + h.RunStateOf(item));
        Require(h.SaidOn.Count == 1, $"the wall-clock run said {h.SaidOn.Count} lines, not one");
        var (channel, message) = h.SaidOn[0];
        Require(channel == 0, "the wall-clock script said on channel " + channel);
        Require(
            message.StartsWith("pst ", StringComparison.Ordinal),
            "the wall-clock script's line is [" + message + "]");
        string text = message["pst ".Length..];
        Require(
            double.TryParse(text, NumberStyles.Float, CultureInfo.InvariantCulture, out double reading),
            "the wall-clock reading [" + text + "] is not a number");

        // The three verdicts. The range is the pin's own test's assertion
        // (OsslReadOnlyTests.cs 127 and 142 assert `osGetPSTWallclock() >= 0.0`)
        // over the whole day; `pacific` is the conversion the pin's body
        // answers, at the clock's travel across the run; and `not-local` tells
        // the host's own reading apart, which is the branch a null zone takes
        // (14146) and which a binding that read `DateTime.Now` would answer.
        Require(reading >= 0.0 && reading < 86400.0, "the reading " + reading + " is outside the day");
        Require(
            Math.Min(CreationWrap(reading, before), CreationWrap(reading, after)) <= 10.0,
            $"the reading {reading} is neither {before} nor {after}, the zone's own conversion across the run");
        Require(
            CreationWrap(reading, DateTime.Now.TimeOfDay.TotalSeconds) > 10.0,
            $"the reading {reading} is the host's local reading, so the call answered DateTime.Now and not the zone");

        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(CreationWallScript))));
        // The asset the run rez's with. The wall clock is ungated, so no stop
        // shout names it, but the line ties the replay's key and the replay's
        // source hash to the pin's own run the way the four written sections'
        // do: the item carries the key, so the line is the item's own and not
        // one written beside the run.
        UUID carried = h.Prim.Inventory.GetInventoryItem(item)?.AssetID ?? UUID.Zero;
        Require(carried == asset, $"the item's asset is {carried}, not this section's {asset}");
        Line(sb, "asset " + carried.ToString());

        Line(sb, "wallclock-live-range true");
        Line(sb, "wallclock-live-pacific true");
        Line(sb, "wallclock-live-not-local true");
        Line(sb, "state " + h.RunStateOf(item));
        Line(sb, "queue " + tap.Queue().Count);

        foreach (var (name, year, month, day, hour, minute, second) in CreationWallCases)
        {
            DateTime utc = new(year, month, day, hour, minute, second, DateTimeKind.Utc);
            long epoch = (long)(utc - CreationEpoch).TotalSeconds;
            // The pin's own cast: `(float)TimeZoneInfo.ConvertTime(...).TimeOfDay.TotalSeconds`,
            // then `F`, which renders a float round-trippably.
            Line(sb, "wallclock-case " + name + " " + epoch.ToString(CultureInfo.InvariantCulture) + " " + F((float)PacificSeconds(pst, utc)));
        }
    }

    /// <summary>
    /// The master-switch-off section for the stamps (the review round's
    /// stance): `[OSSL] AllowOSFunctions = false`, on the region carrying the
    /// `stamps` section's stamp and id — installed, as the `default` section
    /// installs it, so a refusal that came from a region with nothing to
    /// answer instead of from the gate would say something else and fail. The
    /// pin's `Check(level, function, world, host, item)` tests the master
    /// switch before the per-function test (OsslGate.cs 121-123), so the
    /// first stamp call dies with the bare `Check()`'s text — "OSSL
    /// Permission Error: All unsafe OSSL funtions disabled", the upstream
    /// typo and all (115-119) — and the script stops the way the `default`
    /// section's does, with the same kill shout shape naming this section's
    /// own asset key.
    /// </summary>
    private static void RunCreationSwitchOffStamps(StringBuilder sb, bool yengine)
    {
        using var h = new SchedulerHarness(
            cfg => cfg.AddConfig("OSSL").Set("AllowOSFunctions", "false"),
            withYEngine: yengine);
        RequireEngines(h, yengine);
        RegionSettings settings = h.Scene.RegionInfo?.RegionSettings;
        Require(settings != null, "the test scene has no RegionInfo.RegionSettings to carry the stamps");
        settings.LoadedCreationDateTime = CreationStampSeconds;
        settings.LoadedCreationID = CreationStampId;
        Line(sb, "section switch-off-stamps");
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "ossl AllowOSFunctions = false");
        Line(sb, "stamp-datetime " + CreationStampSeconds.ToString(CultureInfo.InvariantCulture));
        Line(sb, "stamp-id " + CreationStampId);
        UUID asset = CreationAsset(6);
        UUID item = h.RezScript(CreationGatedScript, asset);
        WriteRun(sb, h, item, CreationGatedScript, asset, expectStop: true);
    }

    /// <summary>
    /// The master-switch-off section for the wall clock (the review round's
    /// stance): the same `AllowOSFunctions = false` under which the stamps
    /// section above dies, on which `osGetPSTWallclock` answers — its body
    /// reaches neither the gate nor a helper that does (LSLSystemAPI.cs
    /// 14144-14148). The same three verdicts the `wallclock` section holds
    /// where the clock's value would be, over the same bracketing instants:
    /// the reading is inside the day, is the Pacific rule's at the clock's
    /// travel across the run, and is not the host's local reading. A binding
    /// that gated this call — at the master switch or at any level — says
    /// nothing here, the script stops, and the `PumpUntil` below fails.
    /// </summary>
    private static void RunCreationSwitchOffWallclock(StringBuilder sb, bool yengine, TimeZoneInfo pst)
    {
        using var h = new SchedulerHarness(
            cfg =>
            {
                cfg.AddConfig("Chat");
                cfg.AddConfig("OSSL").Set("AllowOSFunctions", "false");
            },
            withYEngine: yengine);
        RequireEngines(h, yengine);
        Line(sb, "section switch-off-wallclock");
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "ossl AllowOSFunctions = false");

        // The clock's travel across the run, bracketing the reading, exactly
        // as the `wallclock` section brackets its own.
        double before = PacificSeconds(pst, DateTime.UtcNow);
        UUID asset = CreationAsset(7);
        UUID item = h.RezScript(CreationWallScript, asset);
        var tap = new EventTap(h, item);
        Require(
            tap.PumpUntil(() => h.SaidOn.Count >= 1 && h.RunStateOf(item) == "Waiting", Cap),
            "the switch-off wall-clock script did not say its reading: " + h.Diagnose(item));
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        double after = PacificSeconds(pst, DateTime.UtcNow);
        Require(h.RunStateOf(item) == "Waiting", "the switch-off wall-clock script is " + h.RunStateOf(item));
        Require(h.SaidOn.Count == 1, $"the switch-off wall-clock run said {h.SaidOn.Count} lines, not one");
        var (channel, message) = h.SaidOn[0];
        Require(channel == 0, "the switch-off wall-clock script said on channel " + channel);
        Require(
            message.StartsWith("pst ", StringComparison.Ordinal),
            "the switch-off wall-clock script's line is [" + message + "]");
        string text = message["pst ".Length..];
        Require(
            double.TryParse(text, NumberStyles.Float, CultureInfo.InvariantCulture, out double reading),
            "the switch-off wall-clock reading [" + text + "] is not a number");

        // The three verdicts, the same tests the `wallclock` section runs:
        // the pin's own assertion over the whole day, the zone's own
        // conversion across the run, and the host's local reading told apart.
        Require(reading >= 0.0 && reading < 86400.0, "the switch-off reading " + reading + " is outside the day");
        Require(
            Math.Min(CreationWrap(reading, before), CreationWrap(reading, after)) <= 10.0,
            $"the switch-off reading {reading} is neither {before} nor {after}, the zone's own conversion across the run");
        Require(
            CreationWrap(reading, DateTime.Now.TimeOfDay.TotalSeconds) > 10.0,
            $"the switch-off reading {reading} is the host's local reading, so the call answered DateTime.Now and not the zone");

        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(CreationWallScript))));
        // The asset the run rez's with, tied to the replay's key the way the
        // `wallclock` section's is: the item carries the key, so the line is
        // the item's own and not one written beside the run.
        UUID carried = h.Prim.Inventory.GetInventoryItem(item)?.AssetID ?? UUID.Zero;
        Require(carried == asset, $"the item's asset is {carried}, not this section's {asset}");
        Line(sb, "asset " + carried.ToString());

        Line(sb, "wallclock-live-range true");
        Line(sb, "wallclock-live-pacific true");
        Line(sb, "wallclock-live-not-local true");
        Line(sb, "state " + h.RunStateOf(item));
        Line(sb, "queue " + tap.Queue().Count);
    }

    /// <summary>
    /// `LSLSystemAPI.cs` 14147's conversion at one fixed instant: the seconds
    /// since midnight, Pacific, as the pin's `(float)` cast answers them.
    /// </summary>
    private static double PacificSeconds(TimeZoneInfo pst, DateTime utc)
        => TimeZoneInfo.ConvertTime(utc, pst).TimeOfDay.TotalSeconds;

    /// <summary>
    /// The circular distance between two readings of the same wall clock, so a
    /// run that crosses midnight still brackets its reading.
    /// </summary>
    private static double CreationWrap(double a, double b)
    {
        double d = Math.Abs(a - b) % 86400.0;
        return Math.Min(d, 86400.0 - d);
    }

    /// <summary>An offset as the seconds it carries, the sign included.</summary>
    private static string CreationSeconds(TimeSpan offset)
        => ((long)offset.TotalSeconds).ToString(CultureInfo.InvariantCulture);

    /// <summary>
    /// creation-cases.txt: the stamp cases and the wall-clock instants, each
    /// line the case name and what it is rendered from, tab separated.
    /// </summary>
    private static string CreationCasesText()
    {
        var sb = new StringBuilder();
        foreach (var (name, expr) in CreationStampCases)
            sb.Append(name).Append('\t').Append(expr).Append('\n');
        foreach (var (name, year, month, day, hour, minute, second) in CreationWallCases)
        {
            DateTime utc = new(year, month, day, hour, minute, second, DateTimeKind.Utc);
            sb.Append(name)
                .Append('\t')
                .Append(((long)(utc - CreationEpoch).TotalSeconds).ToString(CultureInfo.InvariantCulture))
                .Append('\n');
        }
        return sb.ToString();
    }
}
