// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// apparent-time.txt: Q547's recording (P4.G23.2, Apparent time) — the pin's own
// four LSL bodies, run as a script on the pin's own engine over the pin's own
// EnvironmentModule, nine sections.
//
// The rig is Q803's (`Sets/EnvironmentModule.cs`) and Q461's
// (`Sets/SunMoonDay.cs`): a private IniConfigSource carrying the one key
// `Initialise` gates on, then `Initialise`, then `AddRegion`, and the lookup
// required. `RegionLoaded` is never called, for the reason Q803 gives and Q461
// measures — it would disable the module outright on a scene carrying no
// `IEstateModule` and no `IEventQueue`. What this set adds to Q803's is that the
// answers come out of a **script**: `osGetApparentTime`,
// `osGetApparentTimeString`, `osGetApparentRegionTime` and
// `osGetApparentRegionTimeString` are LSLSystemAPI.cs 14127, 14129, 14131 and
// 14133 at Pin10, over `OsslDayFraction` (14116) and `OsslTimeToString`
// (14117-14123), and the script's own text is the witness — the gate's kill,
// the shim's argument and the module's fraction all sit between the pin's LSL
// name and the number in this file.
//
// Nine sections:
//
// - no-module: nothing installed, so `World?.RequestModuleInterface<...>()`
//   answers null and `?? -1f` (14116) reaches each body's `f < 0` test. The four
//   names answer the pin's three no-environment readings — `0`, `"00:00:00"` and
//   `"0:00:00 AM"` — and the script keeps running. The section requires the
//   lookup to be null first, so an answer that came from a region with something
//   to read would say something else and fail.
// - switch-off: the module installed and the master switch off
//   (`[OSSL] AllowOSFunctions = false`). Every body opens with the bare
//   `OsslCheck()` (11747), so the first name dies with the pin's own text —
//   "OSSL Permission Error: All unsafe OSSL funtions disabled", the upstream
//   typo and all (OsslGate.cs 115-119) — and the script is killed. `before` is
//   said first, so the file carries a line that did run beside the stop. This is
//   the row's gate evidence: the four names have no threat level of their own.
// - zero-day-length: an environment whose day length is zero. `((now + offset) %
//   0) / 0` is NaN for every finite `now` and the clamp answers its maximum, so
//   the fraction is `1.0f` at every instant and the four names answer `86400`,
//   `"24:00:00"` and `"12:00:00 PM"` — Q461's zero section reached through the
//   LSL bodies, and the one clock-independent number in the file.
// - parcel-ignored: **requirement (d), the pin's side of it.** The region
//   environment is frozen at noon and a second environment — the shape a parcel
//   with its own environment has — is frozen at a quarter day, and all four
//   names answer the region's. The second is handed to the module the way Q461
//   hands it to `GetDayFractionTime`: as an explicit object, because `m_landChannel`
//   is out of this rig's reach (Q461 measures the six position forms as
//   `null-land-channel`, and `RegionLoaded` is the only place that assigns the
//   field). So this witnesses that the four names do not read a *different*
//   environment when one is beside them; the code reading they never reach
//   `GetEnvironment(Vector3)` (987-994) or `GetEnvironment(x, y)` (997-1004) is
//   `docs/found/Q547.md`'s, and Ferroan's own parcel rig — which can install one
//   — is `crates/ferroan-scene/src/frame/tests/apparent_time_replay.rs`.
// - clock-midnight, clock-before-noon, clock-noon, clock-afternoon and
//   clock-just-under-a-minute: the five fixed clocks this rig freezes, each with
//   its own frozen region environment, its own asset key and its own harness. The
//   row asks for three fixed clocks with the pin's environment module and names
//   none of them, so five is this rig's own choice and a superset of the three.
//
// **How the clock is fixed, and why that is not the whole answer.**
// `GetDayFractionTime` (EnvironmentModule.cs 1013-1018) reads
// `Util.UnixTimeSinceEpochSecs` inside the method and `Util.cs` 1136-1140 reads
// `DateTime.UtcNow` directly, so there is no seam to inject — the engine clock's
// `Clock.SetSourceForTesting` (which the `time` set freezes) is not this clock,
// and Q803 and Q461 both record that. The rig fixes the *time of day* instead:
// `DayLength` at `int.MaxValue`, the largest `int` the field carries, and
// `DayOffset` at `round(target * DayLength - now)`. **The gap between that read
// and the module's own is seconds and not microseconds**, because the offset is
// solved when the section's environment is built and the harness — a whole scene —
// is built after it. Read back from the first re-record's own recording,
// `DayOffset + before` is `target * DayLength + 4.6` at `clock-before-noon` and
// within a second of it at the other six frozen sections; the offset's own
// half-unit rounding is ±0.5 s of each, and `after - before`, the pump the second
// frozen reading waits out, is 0.65 s at the widest. That is 5.7 s against what
// the tightest of the five targets can spend, `0.5 * ulp * DayLength` = 32 s at
// `clock-before-noon`: a margin of five, and not the four orders of magnitude this
// note claimed until the recording was measured. It is enough, and
// what makes it enough is the requirement rather than the arithmetic: each section
// requires the achieved f32 to **be** `target` bit for bit before the script runs
// and again after it, and the fraction moves monotonically with the clock in
// between, so a run whose gap exceeded the margin throws here and writes no file
// at all rather than writing a wrong one. The `said` lines below are therefore the
// target's answers on every run that produced a file, and `verify` compares them
// byte for byte. That is stronger than Q461's shape, whose answers move with the
// clock and ride on masked lines alone.
//
// Midnight is the one clock that cannot be reached that way, and the section says
// so on its own lines. An exact zero needs `now + DayOffset == 0` with
// `DayOffset` an `int` and `now` a fractional double, which no offset gives. The
// rig's own offset lands that sum inside `[-0.5, 0.5]`, and the sum's **sign** is
// the clock's sub-second phase at the instant the section runs and nothing an
// offset controls: a positive sum answers a fraction of up to `0.5 / DayLength`,
// 2.3e-10, and a seconds reading of up to 2.0e-5 that moves with the clock, while
// a negative one clamps to `0.0f`. The section therefore subtracts
// `floor(now) + 300`, so the sum is negative for every phase and lands at about
// −300 s, where C#'s `%` answers a negative
// remainder and `Utils.Clamp` maps it to `0.0f` — **the value the pin answers at
// and either side of midnight**, reached through the clamp's lower arm rather
// than through an exact zero. `midnight-reach` names that and
// `midnight-before-midnight-seconds` carries the 300, so a reader knows the
// mechanism and not only the answer; the section requires the achieved f32 to be
// `0.0f` like the other four, and the replay's own midnight is the exact zero,
// which `apparent_time.rs`'s unit tests render.
//
// The five clocks' targets are the f32 values this file records on their
// `frozen-target` lines, and `crates/ferroan-scene/tests/
// apparent_time_recording.rs` reads them back and passes each to Ferroan's own
// getters. The `clock t <before> <after> target <value> day-offset <n>
// [parcel-day-offset <m>]` line each frozen section writes carries every number
// in the section that moves with the wall clock: the two instants the pin's clock
// read either side of the run, so the replay can recompute the fraction across
// the whole window and not at a point, and the two offsets the rig solved above,
// so the replay can rebuild the section's environment and check that the offset
// it records answers the target at the instants it records.
//
// **Why the offsets are on that line and not on plain ones.** `Program.cs` masks
// every `clock ` line to `clock *` on both sides before it compares and compares
// every other line byte for byte, which is the rule Q803's and Q461's replays
// ride too. `DayOffset` is `round(target * DayLength - now)`, so an offset written
// on a plain line is a different number on every re-record and `verify` would
// fail a run whose eight readings per section were the same bytes — which is
// exactly what happened on the first re-record of this set, and is why the line
// exists. The committed file keeps the real numbers; the mask is a comparison
// rule and not a redaction. The two sections that freeze no clock keep plain
// `region-day-offset` lines, because their offsets are constants the set chose
// and not values the clock produced: `no-module` has no environment and answers
// `none`, and `zero-day-length` rigs `DayLength = 0, DayOffset = 0`.
//
// The script is apparent-time.lsl, one source every section rez's. Its float
// readings go through the shared `F` of `ExactText`, so a float is recorded as
// its sign, significand and power of two and never as a decimal that could round.
// Each section rez's with its own asset key and records it on its `asset` line;
// why one key per section and not one per set is at `ApparentTimeAssetPrefix`.

using OpenSim.Region.CoreModules.World.LightShare;
using OpenSim.Region.Framework.Interfaces;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class ApparentTimeSet : RecordingSet
    {
        public override string Name => "apparent-time";

        public override string Record(string revision, bool yengine) =>
            RunApparentTime(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("apparent-time.lsl", ApparentTimeSource()) };

        /// <summary>
        /// The seven frozen sections each write one `clock t &lt;before&gt;
        /// &lt;after&gt; target &lt;value&gt; day-offset &lt;n&gt;` line carrying
        /// the two instants the pin's own clock read either side of the run and
        /// the offset the rig solved to freeze the fraction there, so the replay
        /// can recompute the day fraction across the window and rebuild the
        /// section's environment from the recording. The tool masks every `clock `
        /// line on both sides before it compares; everything else in the file is
        /// the same bytes on every run, because each section requires the achieved
        /// fraction to be its target bit for bit before and after the script ran,
        /// and because the only numbers the clock still moves are the two offsets,
        /// which are on the masked line and not on plain ones.
        /// </summary>
        public override bool ClockRecorded => true;
    }

    // ── The script ─────────────────────────────────────────────────────────────

    /// <summary>
    /// The eight readings, in the order the row's table lists them: the two float
    /// names, then the two string names at the three argument shapes the pin's
    /// `format24 != 0` test tells apart — `1`, `0` and `-1`. The negative is the
    /// one that matters: the test is `!= 0` and not `> 0`, so a negative asks for
    /// the 24-hour form, and a binding that read the argument as a boolean or
    /// clamped it says the 12-hour line here and fails.
    /// </summary>
    private static readonly (string Name, string Expr)[] ApparentTimeCases =
    {
        ("t", "F(osGetApparentTime())"),
        ("rt", "F(osGetApparentRegionTime())"),
        ("ts24", "osGetApparentTimeString(1)"),
        ("ts12", "osGetApparentTimeString(0)"),
        ("tsneg", "osGetApparentTimeString(-1)"),
        ("rts24", "osGetApparentRegionTimeString(1)"),
        ("rts12", "osGetApparentRegionTimeString(0)"),
        ("rtsneg", "osGetApparentRegionTimeString(-1)"),
    };

    /// <summary>
    /// One source every section rez's: the shared exact-text functions, a
    /// `before` line so a gated run carries something that did say, and the eight
    /// readings. `before` is why the run's line count is
    /// <see cref="ApparentTimeSayCount"/> and not eight.
    /// </summary>
    private static string ApparentTimeSource()
    {
        var sb = new StringBuilder(ExactText);
        sb.Append("default\n{\n    state_entry()\n    {\n");
        sb.Append("        llSay(0, \"before\");\n");
        foreach (var (name, expr) in ApparentTimeCases)
        {
            sb.Append("        llSay(0, \"").Append(name).Append(" \" + ").Append(expr).Append(");\n");
        }
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    private const int ApparentTimeSayCount = 9;

    // ── The frozen clocks ──────────────────────────────────────────────────────

    /// <summary>
    /// The day length every frozen section rigs: `int.MaxValue`, the largest
    /// `int` `ViewerEnvironment.DayLength` carries, so one second of wall clock
    /// moves the fraction by 4.7e-10. **The offset's half-unit rounding is not
    /// the whole of the error**: the gap between the rig's read of `now` and the
    /// module's own is measured at up to 4.6 s inside a section, which is
    /// 2.1e-9 of the fraction on its own, and the pump between the two frozen
    /// readings widens it further. What holds that inside half an ulp is the
    /// section's own bit-for-bit requirement and not the arithmetic — see the
    /// note above the sections. Q461's two day cycles are the pair this
    /// replaces: a short day makes the fraction a function of the second, and a
    /// frozen section cannot hold one.
    /// </summary>
    private const int ApparentTimeFrozenDayLength = int.MaxValue;

    /// <summary>
    /// How far before the rig day's start the midnight section puts
    /// `now + DayOffset`, in seconds. C#'s `%` answers a negative remainder for a
    /// negative numerator and `Utils.Clamp` maps it to `0.0f`, which is the
    /// fraction the pin answers at midnight; 300 s of margin keeps that true
    /// whatever the rez and the pump cost on a loaded host, where the pump's own
    /// cap is <see cref="Cap"/>.
    /// </summary>
    private const int ApparentTimeMidnightMargin = 300;

    /// <summary>
    /// The pin's no-module fraction (LSLSystemAPI.cs 14116): where
    /// `World?.RequestModuleInterface&lt;IEnvironmentModule&gt;()` answers null, the
    /// `?? -1f` is what reaches each of the four bodies' `f &lt; 0` test. The tool
    /// needs it because the `no-module` section installs nothing and so has no
    /// module to ask, and the script's answer there is the one the sentinel
    /// produces.
    /// </summary>
    private const float ApparentTimeNoModuleFraction = -1.0f;

    /// <summary>
    /// The five fixed clocks this rig freezes (the row asks for three and names
    /// none of them), each as the f32 the module must answer. `0.479f` and
    /// `0.49999997f` are the two the row's arithmetic turns
    /// on: the first is a time of day whose seconds are not a round number, and
    /// the second is the largest f32 below half a day, whose `24f * f` is
    /// 11.999999046, whose minutes field is 59.999943 and whose seconds field is
    /// 59.996567, so all three truncate and it answers `11:59:59` where a rounding
    /// implementation carries the minutes to 60 and reaches `12:00:00`.
    /// </summary>
    private static readonly (string Section, float Target)[] ApparentTimeClocks =
    {
        ("clock-midnight", 0.0f),
        ("clock-before-noon", 0.479f),
        ("clock-noon", 0.5f),
        ("clock-afternoon", 0.75f),
        ("clock-just-under-a-minute", 0.49999997f),
    };

    /// <summary>
    /// The asset each section rez's with (Q418 and Q546, for the same reason: the
    /// loader's bytecode cache is a file keyed on the asset id and every harness
    /// of this assembly shares one folder, so two sections on one key would have
    /// the second start the first's compiled script). One key per section, and
    /// this row's block is 54700-54799, so the key carries `0547`.
    /// </summary>
    private const string ApparentTimeAssetPrefix = "00000000-0000-0000-0000-00000547";

    private static UUID ApparentTimeAsset(int section) =>
        new(ApparentTimeAssetPrefix + section.ToString("D4", CultureInfo.InvariantCulture));

    // ── The run ────────────────────────────────────────────────────────────────

    private static string RunApparentTime(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        RunApparentSection(sb, yengine, "no-module", 1, installed: false, switchOff: false,
            expectStop: false, region: null, parcel: null, target: null);
        RunApparentSection(sb, yengine, "switch-off", 2, installed: true, switchOff: true,
            expectStop: true, region: ApparentTimeFrozen(0.5f), parcel: null, target: 0.5f);
        RunApparentSection(sb, yengine, "zero-day-length", 3, installed: true, switchOff: false,
            expectStop: false, region: new ViewerEnvironment { DayLength = 0, DayOffset = 0 },
            parcel: null, target: null);
        RunApparentSection(sb, yengine, "parcel-ignored", 4, installed: true, switchOff: false,
            expectStop: false, region: ApparentTimeFrozen(0.5f), parcel: ApparentTimeFrozen(0.25f),
            target: 0.5f);

        int section = 5;
        foreach ((string name, float target) in ApparentTimeClocks)
        {
            RunApparentSection(sb, yengine, name, section++, installed: true, switchOff: false,
                expectStop: false, region: ApparentTimeFrozen(target), parcel: null, target: target);
        }
        return sb.ToString();
    }

    /// <summary>
    /// A region or parcel environment frozen at <paramref name="target"/>: the
    /// day length every frozen section shares and the offset that puts
    /// `now + DayOffset` at `target * DayLength`, or, at midnight, some seconds
    /// before the day's start so the remainder is negative and the clamp answers
    /// `0.0f`. See the header for why midnight cannot be an exact zero.
    /// </summary>
    private static ViewerEnvironment ApparentTimeFrozen(float target)
    {
        double now = Util.UnixTimeSinceEpochSecs();
        double want = target == 0.0f
            ? -(double)ApparentTimeMidnightMargin
            : (double)target * ApparentTimeFrozenDayLength;
        long offset = target == 0.0f
            ? -(long)Math.Floor(now) - ApparentTimeMidnightMargin
            : (long)Math.Round(want - now, MidpointRounding.AwayFromZero);
        Require(
            offset >= int.MinValue && offset <= int.MaxValue,
            $"the offset {offset} for target {F(target)} does not fit DayOffset, an int");
        return new ViewerEnvironment { DayLength = ApparentTimeFrozenDayLength, DayOffset = (int)offset };
    }

    /// <summary>
    /// One section: a harness with the section's `[OSSL]` keys and its installed
    /// environment module, the region and parcel environments the section froze,
    /// and the script's run. <paramref name="target"/> is the f32 the region must
    /// answer, required before the rez and again after it, or null where the
    /// section freezes no clock.
    /// </summary>
    private static void RunApparentSection(
        StringBuilder sb,
        bool yengine,
        string section,
        int assetSlot,
        bool installed,
        bool switchOff,
        bool expectStop,
        ViewerEnvironment region,
        ViewerEnvironment parcel,
        float? target)
    {
        using var h = new SchedulerHarness(
            cfg =>
            {
                if (switchOff)
                    cfg.AddConfig("OSSL").Set("AllowOSFunctions", "false");
            },
            withYEngine: yengine);
        RequireEngines(h, yengine);

        // Q803's rig, and Q461's: the cap gate, Initialise, AddRegion, and the
        // lookup required. RegionLoaded is never called, for the reason both give.
        EnvironmentModule module = null;
        if (installed)
        {
            var config = new IniConfigSource();
            config.AddConfig("ClientStack.LindenCaps").Set("Cap_EnvironmentSettings", "localhost");
            module = new EnvironmentModule();
            module.Initialise(config);
            module.AddRegion(h.Scene);
            Require(
                h.Scene.RequestModuleInterface<IEnvironmentModule>() != null,
                "the scene does not resolve the IEnvironmentModule the module registered");
        }
        else
        {
            Require(
                h.Scene.RequestModuleInterface<IEnvironmentModule>() is null,
                "the section installs no module but the scene resolves one, so its answers are not the no-module ones");
        }
        if (region != null)
            h.Scene.RegionEnvironment = region;

        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "ossl " + (switchOff ? "AllowOSFunctions = false" : "(shipped)"));
        Line(sb, "module " + (installed ? "installed" : "none"));
        Line(sb, "region-day-length " + DayWord(region?.DayLength));
        // A plain offset line only where the set chose the offset and not the
        // clock: `verify` compares every line that is not `clock ` byte for byte,
        // and an offset solved from `now` written here would differ on every
        // re-record. Where a section has a clock line its offsets ride that line
        // and are masked with it, which is what `ApparentTimeClockLine` writes.
        if (target == null)
            Line(sb, "region-day-offset " + DayWord(region?.DayOffset));
        if (parcel != null)
            Line(sb, "parcel-day-length " + DayWord(parcel.DayLength));
        if (region != null)
        {
            Require(
                ReferenceEquals(module.GetRegionEnvironment(), region),
                "GetRegionEnvironment answered an environment other than the one the scene carries");
            Line(sb, "region-environment-is-the-scene-object true");
        }
        if (target == 0.0f)
        {
            // Midnight's own disclosure, on the file: the answer is the clamp's
            // lower arm and not an exact zero, and the margin is what keeps it so.
            Line(sb, "midnight-reach negative-remainder-clamped-to-zero");
            Line(sb, "midnight-before-midnight-seconds " + ApparentTimeMidnightMargin.ToString(CultureInfo.InvariantCulture));
        }
        if (target != null)
            Line(sb, "frozen-target " + F(target.Value));

        // The instant the run reads, either side of it. The two reads of the pin's
        // clock bracket the rez and the pump, which is what the answers came out
        // of, so the replay recomputes at the whole window and not at a point.
        double before = installed ? Util.UnixTimeSinceEpochSecs() : 0.0;
        if (target != null)
            RequireFrozen(target.Value, module.GetRegionDayFractionTime(), section);

        string source = ApparentTimeSource();
        UUID asset = ApparentTimeAsset(assetSlot);
        UUID item = h.RezScript(source, asset);
        var tap = new EventTap(h, item);
        if (expectStop)
        {
            Require(
                tap.PumpUntil(() => h.RunStateOf(item) == "Killed", Cap),
                "the script was not stopped by the gate: " + h.Diagnose(item));
            Require(!h.IsOnRunQueue(item), "the stopped script is still on the run queue");
        }
        else
        {
            Require(
                tap.PumpUntil(
                    () => h.SaidOn.Count >= ApparentTimeSayCount && h.RunStateOf(item) == "Waiting",
                    Cap),
                "the script did not say every reading: " + h.Diagnose(item));
        }
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        string status = h.StatusOf(item);
        if (expectStop)
        {
            Require(
                status.Contains("RunState=Killed") && status.Contains("GeneralEnable=False"),
                "the stopped script's status is " + status);
        }
        else
        {
            Require(h.RunStateOf(item) == "Waiting", "the script is " + h.RunStateOf(item) + ", not Waiting");
            Require(
                h.SaidOn.Count(s => s.Channel == 0) == ApparentTimeSayCount,
                $"the script said {h.SaidOn.Count(s => s.Channel == 0)} lines on channel 0, not {ApparentTimeSayCount}");
            // Every case said exactly once, so the reads below cannot take a
            // neighbour's line and a case that never ran fails here.
            foreach ((string name, _) in ApparentTimeCases)
                ApparentTimeSaid(h, name);
        }

        if (target != null)
        {
            // The rig held across the run: the fraction the module answers now is
            // still the target, so the says above were taken at it and not near it.
            RequireFrozen(target.Value, module.GetRegionDayFractionTime(), section);
        }
        // The fraction the module answers after the run, which is the fraction the
        // says below were taken at: the pin's `?? -1f` (LSLSystemAPI.cs 14116)
        // where no module is installed, and the module's own answer where one is.
        float direct = installed ? module.GetRegionDayFractionTime() : ApparentTimeNoModuleFraction;
        // The seconds the pin's body answers over it, `f < 0 ? 0f : 86400f * f`
        // (14127), written out here and not called: this is the tool's side of the
        // comparison, and a call would compare the pin with itself.
        float expected = direct < 0.0f ? 0.0f : 86400f * direct;
        double after = installed ? Util.UnixTimeSinceEpochSecs() : 0.0;

        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
        // The asset the run rez's with, which a gate's stop shout names. The item
        // carries the key, so the line is the item's own and not one written
        // beside the run.
        UUID carried = h.Prim.Inventory.GetInventoryItem(item)?.AssetID ?? UUID.Zero;
        Require(carried == asset, $"the item's asset is {carried}, not this section's {asset}");
        Line(sb, "asset " + carried.ToString());

        if (!expectStop)
        {
            // The script's float answers are the pin's own `86400f * f` over the
            // fraction the module answered, so a name whose body read something
            // else — a parcel, a default, a rounded product — fails here rather
            // than in the replay.
            float said = ParseExactText(ApparentTimeSaid(h, "t"));
            Require(
                FloatBits(said) == FloatBits(expected),
                $"the script's osGetApparentTime answered {F(said)} and the module's fraction {F(direct)} gives {F(expected)}");
            float regionSaid = ParseExactText(ApparentTimeSaid(h, "rt"));
            Require(
                FloatBits(regionSaid) == FloatBits(said),
                $"osGetApparentRegionTime answered {F(regionSaid)} and osGetApparentTime answered {F(said)}: the pin's two bodies are the same line");
            Require(
                ApparentTimeSaid(h, "ts24") == ApparentTimeSaid(h, "tsneg"),
                "the 24-hour form and the negative argument's form differ: the pin's test is format24 != 0");
            Require(
                ApparentTimeSaid(h, "rts24") == ApparentTimeSaid(h, "rtsneg"),
                "the region string's 24-hour form and its negative argument's differ");
            Require(
                ApparentTimeSaid(h, "ts12") != ApparentTimeSaid(h, "ts24"),
                "the 12-hour and 24-hour forms are the same string");
            if (parcel != null)
            {
                // Requirement (d) at the pin: a second environment beside the
                // region's, frozen at a quarter day, and the four names answer the
                // region's noon. A name that read the parcel answers 06:00:00.
                float parcelFraction = module.GetDayFractionTime(parcel);
                Require(
                    FloatBits(parcelFraction) == FloatBits(0.25f),
                    $"the parcel environment answered {F(parcelFraction)}, not the quarter day it is frozen at");
                Require(
                    FloatBits(parcelFraction) != FloatBits(direct),
                    "the parcel and the region answer one fraction, so the split this section exists to show is not in the file");
                Line(sb, "parcel-fraction " + F(parcelFraction));
                Require(
                    ApparentTimeSaid(h, "ts24") == "12:00:00",
                    $"the region string answered {ApparentTimeSaid(h, "ts24")} at a frozen noon, not the region's 12:00:00");
            }
        }

        foreach (var (channel, message) in h.SaidOn)
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        Line(sb, "state " + h.RunStateOf(item));
        Line(sb, "status " + status);
        Line(sb, "on-run-queue " + (h.IsOnRunQueue(item) ? "true" : "false"));
        Line(sb, "queue " + tap.Queue().Count);
        if (target != null)
            Line(sb, ApparentTimeClockLine(before, after, target.Value, region, parcel));
    }

    /// <summary>One of the two `int` day words, or `none` for a section with no environment.</summary>
    private static string DayWord(int? value)
        => value == null ? "none" : value.Value.ToString(CultureInfo.InvariantCulture);

    /// <summary>An instant in the form the other clock lines carry, `R` and invariant.</summary>
    private static string ApparentTimeInstant(double value) => value.ToString("R", CultureInfo.InvariantCulture);

    /// <summary>
    /// A frozen section's one `clock ` line, carrying every number in the section
    /// that moves with the wall clock: the two instants the pin's own clock read
    /// either side of the run, the `f32` the section froze the day fraction at, and
    /// the `DayOffset` the rig solved to put `now + DayOffset` there — plus the
    /// parcel's, in the one section that rigs a second environment.
    ///
    /// <para>
    /// The offsets are written here and not on plain `region-day-offset` lines
    /// because <c>Program.cs</c> masks every `clock ` line to `clock *` on both
    /// sides before it compares, and compares every other line byte for byte.
    /// `DayOffset` is `round(target * DayLength - now)`, so a plain line carrying
    /// one differs on every re-record and `verify` would fail a run whose eight
    /// readings per section were the same bytes. The committed file keeps the real
    /// numbers — the mask is a comparison rule and not a redaction — so the replay
    /// still rebuilds each section's environment from them and still checks that
    /// the offset it records answers the target at the instants it records.
    /// </para>
    /// </summary>
    private static string ApparentTimeClockLine(
        double before,
        double after,
        float target,
        ViewerEnvironment region,
        ViewerEnvironment parcel)
    {
        var sb = new StringBuilder();
        sb.Append("clock t ")
            .Append(ApparentTimeInstant(before))
            .Append(' ')
            .Append(ApparentTimeInstant(after))
            .Append(" target ")
            .Append(F(target))
            .Append(" day-offset ")
            .Append(DayWord(region?.DayOffset));
        if (parcel != null)
            sb.Append(" parcel-day-offset ").Append(DayWord(parcel.DayOffset));
        return sb.ToString();
    }

    /// <summary>
    /// The frozen section's own requirement: the fraction the module answered **is**
    /// the target, bit for bit. `==` on two floats would call a signed zero and its
    /// opposite equal and would let a one-ulp answer pass, and the whole point of
    /// freezing the clock is that the file's other lines are then the same bytes on
    /// every run.
    /// </summary>
    private static void RequireFrozen(float target, float achieved, string section)
    {
        Require(
            FloatBits(achieved) == FloatBits(target),
            $"the {section} section's environment answered {F(achieved)}, not the {F(target)} it is frozen at: "
                + "the clock could not be fixed, so this section's answers are not reproducible");
    }

    /// <summary>
    /// The one line the script said for a case, and the text after its name. A
    /// case that said nothing or said twice fails rather than reading a neighbour,
    /// because `t` is a prefix of nothing here but `rt`, `ts24` and the rest are
    /// each other's prefixes and a loose match would read the wrong one.
    /// </summary>
    private static string ApparentTimeSaid(SchedulerHarness h, string name)
    {
        string prefix = name + " ";
        string[] matches = h.SaidOn
            .Where(s => s.Channel == 0 && s.Message.StartsWith(prefix, StringComparison.Ordinal))
            .Select(s => s.Message)
            .ToArray();
        Require(matches.Length == 1, $"the script said {matches.Length} lines beginning '{prefix}'");
        return matches[0][prefix.Length..];
    }
}