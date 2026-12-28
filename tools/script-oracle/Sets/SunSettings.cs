// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// sun-settings.txt: Q520's recording of the P4.G15.4 sun row, the seven `os*`
// names whose pin bodies are `Source/Phlox.ScriptEngine/LSLSystemAPI.cs`
// 13539-13551 (`osSetRegionSunSettings`), 13554-13556
// (`osSetEstateSunSettings`), 13560-13564 (`osGetCurrentSunHour`),
// 13568-13581 (`OsslSunParam`, the fold the two getters share), 13584
// (`osGetSunParam`), 13587 (`osSunGetParam`), 13590-13594 (`osSetSunParam`)
// and 13597-13601 (`osSunSetParam`) at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a. They read the environment module
// at `Source/OpenSim.Region.CoreModules/World/LightShare/EnvironmentModule.cs`
// 997-1004 (`GetEnvironment` of a position), 1007-1010
// (`GetRegionEnvironment`), 1013-1018 (`GetDayFractionTime`), 1021-1024
// (`GetRegionDayFractionTime`) and 1099-1102 (`GetDayLength` of a position),
// and the gate is `Source/Phlox.ScriptEngine/OsslGate.cs` 115-119 (`Check`, the
// master switch), 121-128 (`Check` with a threat level) and 133-247 (`Test`, the
// threat level and the `Allow_` forms). Every answer in this file is the pinned
// Phlox engine's own; nothing here is computed by this file.
//
// Phlox only, for the reason Q462's set gives and `docs/found/Q520.md` records:
// the YEngine copy of `osSetEstateSunSettings` holds its
// `OsslCheck(TlHigh, …)` in a block comment, so the two engines disagree on the
// sixth name and the row follows Phlox. `Record` therefore refuses a
// `--yengine` run rather than committing a file that mode would change, as
// `Sets/Environment.cs` 686 and `Sets/ParcelMediaSip.cs` do.
//
// ── Why one harness per section ────────────────────────────────────────────
//
// A gated call that is refused throws, and the throw kills the script
// (`OsslGate.cs` 127-130). Two of the seven names are `TlHigh` and the ceiling
// this repository ships is `VeryLow` (`OsslGate.cs` 96-108), so under the
// shipped stance both writes die at their first statement; a section that
// carries a refusal cannot carry a read after it, and two refusals cannot share
// a script. Every section therefore stands its own harness, its own rig and its
// own part. The thirteen below are the whole of the row:
//
//   params-parcel         the ten admitted reads from a part in band a -- the
//                         parcel's 86400 day length against the region's 7200,
//                         the four EEP-fixed parameters, the default arm, the
//                         upper-case fold and the empty name -- under both
//                         names, and the two setters' no-op read back
//   params-region-band    the same fold from a part in band b, which carries no
//                         environment of its own and so falls through to the
//                         region's 7200 (`GetEnvironment` 999-1003)
//   params-no-module      the fold with no environment module on the scene:
//                         14400 from `OsslSunParam`'s own null arm (13571-13572)
//                         and 0 from `osGetCurrentSunHour`'s (13562-13563)
//   sun-hour-midnight     `osGetCurrentSunHour` at a clock frozen at 0.0, which
//   sun-hour-quarter      is reached through `Utils.Clamp`'s lower arm and not
//   sun-hour-noon         through an exact zero, and with the region frozen at
//   sun-hour-afternoon    0.25, 0.5 and 0.75 -- and in the quarter's section the
//                         parcel band frozen at 0.75 too, so the answer
//                         witnesses that the hour reads the region's fraction and
//                         not the parcel's
//   write-refused-region  `osSetRegionSunSettings` under the shipped ceiling
//   write-refused-estate  `osSetEstateSunSettings` under the shipped ceiling
//   write-owner-off       `Allow_osSetRegionSunSettings = <the part's owner>`
//   write-owner-wrap      admits the write at the ceiling this repository ships,
//   write-owner-refused   because the uuid form replaces the threat-level test
//                         (`OsslGate.cs` 207-218): the owner's part is admitted
//                         and the stranger's under the same line is refused, and
//                         the write's one visible bit is read back either side
//   switch-off            `AllowOSFunctions = false` against
//                         `osGetCurrentSunHour`, the one name the bare
//                         `OsslCheck()` gates
//
// ── What the write can and cannot witness ──────────────────────────────────
//
// `osSetRegionSunSettings` writes three fields of `RegionInfo.RegionSettings`
// and `docs/found/Q520.md` records that two of them are dead: `FixedSun`
// (`Source/OpenSim.Framework/RegionSettings.cs` 397-401) and `SunPosition`
// (403-407) are constant getters over empty setters, and `SunVector` (377-381)
// beside them. So the wrap at 13543-13544 and the `+ 6` at 13546 compute values
// nothing reads, and the only bit of the write a recording can carry is
// `UseEstateSun` (363-368), which ships `true` and the two admitted sections
// move to `false` and back. `rs.Save()` (13548) is `OnSave?.Invoke(this)`
// (`RegionSettings.cs` 120-123) and a harness scene subscribes to nothing, so
// it neither persists nor throws, and `TriggerEstateToolsSunUpdate` (13550) has
// no subscriber either. The recording says so on its own `region-settings-`
// lines rather than leaving the reader to infer it, and `write-owner-wrap` is
// the section that carries the wrap: its `SunPosition` reads 0 afterwards,
// which is the dead setter and not the arithmetic.
//
// ── The clock ──────────────────────────────────────────────────────────────
//
// `GetDayFractionTime` reads `Util.UnixTimeSinceEpochSecs()` inside the method
// (1016) and there is no seam to inject, so the three frozen sections take
// Q547's rig: `DayLength` at `int.MaxValue` and `DayOffset` at
// `round(target * DayLength - now)`, the achieved fraction required to equal the
// target bit for bit before the rez and again after it, and every number that
// moves with the wall clock written on one `clock ` line, which `Program.cs`
// masks to `clock *` on both sides before it compares. The other nine sections
// read no clock -- `GetDayLength` answers an `int` the rig chose -- and write no
// `clock ` line.
//
// ── The death line ─────────────────────────────────────────────────────────
//
// A refused call kills the script and the engine puts one line on the debug
// channel: `Script error: Script <asset id> encountered a problem and was
// stopped: <the gate's message>`. The asset id is the rez's own and
// `RezScriptInto` gives item and asset `UUID.Random()` (the pin's
// `Tests/InWorldz.Phlox.Tests/SchedulerHarness.cs` 311-314), so that line cannot
// be recorded byte for byte from a part this set rezzes into -- and it must be a
// part of this set's, because the harness's own prim is created with
// `UUID.Random()` as its owner (the same file, 118), which no `Allow_` line can
// name and which no two runs share. What is recorded instead is the line's
// channel and count on a `death` line, behind a requirement that its text be the
// script's own error carrying the gate's refusal, so a death from any other
// cause fails the run rather than being shaped away. The gate's message itself
// rides the `status` line's `terminated=`, verbatim and without the id. Q541's
// and Q547's sets record the line whole because both rez through `RezScript`
// under a pinned asset id and neither needs a part of its own.
//
// The rig is Q462's and Q521's: the land channel over the harness's own
// (`Sets/ParcelMediaMusic.cs` 1126 `ParcelLandChannel`, reused here unchanged),
// the region environment, the module registered the way Q803 registers it and
// not through `SetupSceneModules`, and the one private field `RegionLoaded`
// would have assigned (`Sets/Environment.cs` 757-853). The float text is
// `Program.cs` 765-779's `ExactText` and its `ParseExactText` and `FloatBits`
// are `Sets/Time.cs` 541 and 552, so an answer one ulp off the pin's does not
// read the same.

using OpenSim.Region.CoreModules.World.LightShare;
using OpenSim.Region.Framework.Interfaces;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class SunSettingsSet : RecordingSet
    {
        public override string Name => "sun-settings";

        public override string Record(string revision, bool yengine) => RunSunSettings(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs => SunSettingsInputFiles();

        /// <summary>Three sections freeze the wall clock, so three carry a `clock ` line.</summary>
        public override bool ClockRecorded => true;
    }

    // ── The identifiers and the rig's numbers ────────────────────────────────
    //
    // These come before the section table and not after it because a C# static
    // field initialiser reads the fields the text it builds names in
    // *declaration* order (`Sets/Environment.cs` 313-320 records the trap). The
    // table's stance text interpolates the owner's uuid, so the uuids are here.
    // Every id is a value no other set uses: Q462 takes `00000000462x`, Q521
    // takes `00000000521x` and Q547 takes `00000547xxxx`, and this row's block is
    // `000005200xxx` -- the identities at `02xx`, and no asset key, because
    // `RezScriptInto` gives every rez a random one.

    /// <summary>The part's owner: the uuid the `Allow_` line names and the gate asks about.</summary>
    private static readonly UUID SunSettingsOwner = new("00000000-0000-0000-0000-000005200201");

    /// <summary>An owner that is not the one the `Allow_` line names, which is what the gate refuses.</summary>
    private static readonly UUID SunSettingsStranger = new("00000000-0000-0000-0000-000005200202");

    /// <summary>The two parcels' ids, band a the one the caller owns.</summary>
    private static readonly UUID SunSettingsParcelA = new("00000000-0000-0000-0000-000005200203");
    private static readonly UUID SunSettingsParcelB = new("00000000-0000-0000-0000-000005200204");

    /// <summary>The three parts' keys: the owner's in band a, the owner's in band b, the stranger's.</summary>
    private static readonly UUID SunSettingsPartKey = new("00000000-0000-0000-0000-000005200205");
    private static readonly UUID SunSettingsRegionKey = new("00000000-0000-0000-0000-000005200206");
    private static readonly UUID SunSettingsStrangerKey = new("00000000-0000-0000-0000-000005200207");

    private const string SunSettingsPrimName = "Q520 sun prim";
    private const string SunSettingsRegionPrimName = "Q520 sun prim in band b";
    private const string SunSettingsStrangerPrimName = "Q520 stranger sun prim";

    /// <summary>The two parcels' flags word, as Q462's and Q521's rigs use.</summary>
    private const uint SunSettingsScripts = 0x2;

    /// <summary>The region's day cycle, unfrozen: the two numbers Q462's rig gives the region.</summary>
    private const int SunSettingsRegionDayLength = 7200;
    private const int SunSettingsRegionDayOffset = 1800;

    /// <summary>Band a's day cycle, unfrozen: the parcel length Q462's rig distinguishes from the region's.</summary>
    private const int SunSettingsParcelDayLength = 86400;
    private const int SunSettingsParcelDayOffset = 43200;

    /// <summary>The day length every frozen section shares: the largest `int` the field carries.</summary>
    private const int SunSettingsFrozenDayLength = int.MaxValue;

    /// <summary>
    /// How far below zero the midnight section puts `now + DayOffset`, the margin
    /// Q547's set uses and for the reason it gives: an exact zero needs
    /// `now + DayOffset == 0` with `DayOffset` an `int` and `now` a fractional
    /// double, and the rig's own offset lands the sum inside `[-0.5, 0.5]`, whose
    /// **sign** is the clock's sub-second phase and which no offset controls. A
    /// negative sum is the one that answers `0.0f`, through `Utils.Clamp`'s lower
    /// arm rather than through an exact zero, and 300 s is far enough below zero
    /// that the phase cannot reach it.
    /// </summary>
    private const double SunSettingsMidnightMargin = 300;

    /// <summary>
    /// The four read positions: band a, band b, the stranger's part inside band
    /// a, and one past both bands, which the channel answers no parcel for and
    /// which is the position the module's own null-parcel arm reads.
    /// </summary>
    private static readonly Vector3 SunSettingsAtParcel = new(12.5f, 12.5f, 23f);
    private static readonly Vector3 SunSettingsAtRegion = new(200.5f, 12.5f, 23f);
    private static readonly Vector3 SunSettingsAtStranger = new(40f, 60f, 23f);
    private static readonly Vector3 SunSettingsAtOutside = new(300f, 12.5f, 23f);

    // ── The section's shape ──────────────────────────────────────────────────

    /// <summary>One section's `[OSSL]` stance.</summary>
    private enum SunSettingsStance
    {
        /// <summary>No `[OSSL]` keys at all, which is what this repository ships.</summary>
        Shipped,

        /// <summary>`AllowOSFunctions = false`, the master switch off.</summary>
        SwitchOff,

        /// <summary>`Allow_osSetRegionSunSettings = <the owner's uuid>`.</summary>
        OwnerList,
    }

    /// <summary>Which of the three parts a section's script runs in.</summary>
    private enum SunSettingsPart
    {
        /// <summary>The owner's part, inside band a.</summary>
        Owner,

        /// <summary>The owner's part, inside band b, which carries no environment of its own.</summary>
        RegionBand,

        /// <summary>The stranger's part, inside band a.</summary>
        Stranger,
    }

    /// <summary>
    /// One case: its name, the LSL statements it runs already indented, and the
    /// float the pin answers for a read -- null for a write, whose observable is
    /// the region's settings and not a said line.
    /// </summary>
    private readonly record struct SunSettingsCase(string Name, string Statements, float? Expected);

    /// <summary>
    /// One section: the rig it builds, the script it runs and the three things
    /// the run must witness. <see cref="UseEstateSunAfter"/> is the bit of
    /// `RegionSettings` the write moves, or leaves, and <see cref="Terminated"/>
    /// is the gate's own text a refused call leaves in the scheduler's status --
    /// verbatim, upstream typo and the two spaces after the period included, so
    /// a pin that rewords a refusal fails `generate` rather than committing a new
    /// one. Both are null where the section has nothing to say about them.
    /// </summary>
    private readonly record struct SunSettingsSection(
        string Name,
        bool Installed,
        SunSettingsStance Stance,
        SunSettingsPart Part,
        float? Target,
        float? ParcelTarget,
        bool ExpectStop,
        bool WatchedSettings,
        bool? UseEstateSunAfter,
        string Terminated,
        SunSettingsCase[] Cases);

    private static string SunSettingsStanceText(SunSettingsStance stance) => stance switch
    {
        SunSettingsStance.Shipped => "(no keys)",
        SunSettingsStance.SwitchOff => "AllowOSFunctions = false",
        SunSettingsStance.OwnerList => "Allow_osSetRegionSunSettings = " + SunSettingsOwner.ToString(),
        _ => throw new ArgumentOutOfRangeException(nameof(stance)),
    };

    private static void SunSettingsConfigure(IConfigSource config, SunSettingsStance stance)
    {
        switch (stance)
        {
            case SunSettingsStance.Shipped:
                break;
            case SunSettingsStance.SwitchOff:
                config.AddConfig("OSSL").Set("AllowOSFunctions", "false");
                break;
            case SunSettingsStance.OwnerList:
                config.AddConfig("OSSL").Set("Allow_osSetRegionSunSettings", SunSettingsOwner.ToString());
                break;
            default:
                throw new ArgumentOutOfRangeException(nameof(stance));
        }
    }

    private static (UUID Owner, UUID Key, string Name, Vector3 At) SunSettingsPartOf(SunSettingsPart part) => part switch
    {
        SunSettingsPart.Owner => (SunSettingsOwner, SunSettingsPartKey, SunSettingsPrimName, SunSettingsAtParcel),
        SunSettingsPart.RegionBand => (SunSettingsOwner, SunSettingsRegionKey, SunSettingsRegionPrimName, SunSettingsAtRegion),
        SunSettingsPart.Stranger => (SunSettingsStranger, SunSettingsStrangerKey, SunSettingsStrangerPrimName, SunSettingsAtStranger),
        _ => throw new ArgumentOutOfRangeException(nameof(part)),
    };

    /// <summary>One read: say the case's name and the exact text of a float answer.</summary>
    private static SunSettingsCase SunSettingsRead(string name, string expr, float expected) =>
        new(name, "        llSay(0, \"" + name + " \" + F(" + expr + "));", expected);

    /// <summary>One write: run the statement, then say the case's name so the pump has a mark.</summary>
    private static SunSettingsCase SunSettingsWrite(string name, string statement) =>
        new(name,
            "        " + statement + ";\n        llSay(0, \"" + name + " done\");",
            null);

    // ── The thirteen sections ──────────────────────────────────────────────────

    private static SunSettingsSection[] SunSettingsSections() => new[]
    {
        new SunSettingsSection(
            "params-parcel", Installed: true, SunSettingsStance.Shipped, SunSettingsPart.Owner,
            Target: null, ParcelTarget: null, ExpectStop: false, WatchedSettings: false,
            UseEstateSunAfter: null, Terminated: null,
            new[]
            {
                SunSettingsRead("parcel-day-length", "osGetSunParam(\"day_length\")", 86400f),
                SunSettingsRead("parcel-year-length", "osGetSunParam(\"year_length\")", 365f),
                SunSettingsRead("parcel-day-night-offset", "osGetSunParam(\"day_night_offset\")", 0f),
                SunSettingsRead("parcel-update-interval", "osGetSunParam(\"update_interval\")", 0.1f),
                SunSettingsRead("parcel-day-time-scale", "osGetSunParam(\"day_time_sun_hour_scale\")", 1f),
                SunSettingsRead("parcel-unknown-name", "osGetSunParam(\"no-such-parameter\")", 0f),
                SunSettingsRead("parcel-upper-case-name", "osGetSunParam(\"DAY_LENGTH\")", 86400f),
                SunSettingsRead("parcel-empty-name", "osGetSunParam(\"\")", 0f),
                SunSettingsRead("parcel-deprecated-day-length", "osSunGetParam(\"day_length\")", 86400f),
                SunSettingsRead("parcel-deprecated-year-length", "osSunGetParam(\"year_length\")", 365f),
                new SunSettingsCase(
                    "set-sun-param",
                    "        osSetSunParam(\"day_length\", 1000.0);\n"
                        + "        llSay(0, \"set-sun-param \" + F(osGetSunParam(\"day_length\")));",
                    86400f),
                new SunSettingsCase(
                    "set-sun-param-deprecated",
                    "        osSunSetParam(\"year_length\", 500.0);\n"
                        + "        llSay(0, \"set-sun-param-deprecated \" + F(osSunGetParam(\"year_length\")));",
                    365f),
            }),

        new SunSettingsSection(
            "params-region-band", Installed: true, SunSettingsStance.Shipped, SunSettingsPart.RegionBand,
            Target: null, ParcelTarget: null, ExpectStop: false, WatchedSettings: false,
            UseEstateSunAfter: null, Terminated: null,
            new[]
            {
                SunSettingsRead("region-band-day-length", "osGetSunParam(\"day_length\")", 7200f),
                SunSettingsRead("region-band-deprecated-day-length", "osSunGetParam(\"day_length\")", 7200f),
                SunSettingsRead("region-band-year-length", "osGetSunParam(\"year_length\")", 365f),
            }),

        new SunSettingsSection(
            "params-no-module", Installed: false, SunSettingsStance.Shipped, SunSettingsPart.Owner,
            Target: null, ParcelTarget: null, ExpectStop: false, WatchedSettings: false,
            UseEstateSunAfter: null, Terminated: null,
            new[]
            {
                SunSettingsRead("no-module-day-length", "osGetSunParam(\"day_length\")", 14400f),
                SunSettingsRead("no-module-deprecated-day-length", "osSunGetParam(\"day_length\")", 14400f),
                SunSettingsRead("no-module-year-length", "osGetSunParam(\"year_length\")", 365f),
                SunSettingsRead("no-module-sun-hour", "osGetCurrentSunHour()", 0f),
            }),

        new SunSettingsSection(
            "sun-hour-quarter", Installed: true, SunSettingsStance.Shipped, SunSettingsPart.Owner,
            Target: 0.25f, ParcelTarget: 0.75f, ExpectStop: false, WatchedSettings: false,
            UseEstateSunAfter: null, Terminated: null,
            new[] { SunSettingsRead("t", "osGetCurrentSunHour()", 6f) }),

        new SunSettingsSection(
            "sun-hour-noon", Installed: true, SunSettingsStance.Shipped, SunSettingsPart.Owner,
            Target: 0.5f, ParcelTarget: null, ExpectStop: false, WatchedSettings: false,
            UseEstateSunAfter: null, Terminated: null,
            new[] { SunSettingsRead("t", "osGetCurrentSunHour()", 12f) }),

        new SunSettingsSection(
            "sun-hour-afternoon", Installed: true, SunSettingsStance.Shipped, SunSettingsPart.Owner,
            Target: 0.75f, ParcelTarget: null, ExpectStop: false, WatchedSettings: false,
            UseEstateSunAfter: null, Terminated: null,
            new[] { SunSettingsRead("t", "osGetCurrentSunHour()", 18f) }),

        // The fourth hour the entry file's replay fixes, and the one that
        // witnesses the clamp's lower arm rather than the arithmetic: `24f * 0f`
        // is `0f` whether the fraction came from a clamp or from a multiply.
        new SunSettingsSection(
            "sun-hour-midnight", Installed: true, SunSettingsStance.Shipped, SunSettingsPart.Owner,
            Target: 0.0f, ParcelTarget: null, ExpectStop: false, WatchedSettings: false,
            UseEstateSunAfter: null, Terminated: null,
            new[] { SunSettingsRead("t", "osGetCurrentSunHour()", 0f) }),

        new SunSettingsSection(
            "write-refused-region", Installed: true, SunSettingsStance.Shipped, SunSettingsPart.Owner,
            Target: null, ParcelTarget: null, ExpectStop: true, WatchedSettings: true,
            UseEstateSunAfter: true,
            Terminated: "OSSL Permission Error: osSetRegionSunSettings permission denied.  "
                + "Allowed threat level is VeryLow but function threat level is High",
            new[] { SunSettingsWrite("write", "osSetRegionSunSettings(1, 0, 6.0)") }),

        new SunSettingsSection(
            "write-refused-estate", Installed: true, SunSettingsStance.Shipped, SunSettingsPart.Owner,
            Target: null, ParcelTarget: null, ExpectStop: true, WatchedSettings: true,
            UseEstateSunAfter: true,
            Terminated: "OSSL Permission Error: osSetEstateSunSettings permission denied.  "
                + "Allowed threat level is VeryLow but function threat level is High",
            new[] { SunSettingsWrite("write", "osSetEstateSunSettings(0, 6.0)") }),

        new SunSettingsSection(
            "write-owner-off", Installed: true, SunSettingsStance.OwnerList, SunSettingsPart.Owner,
            Target: null, ParcelTarget: null, ExpectStop: false, WatchedSettings: true,
            UseEstateSunAfter: false, Terminated: null,
            new[] { SunSettingsWrite("write", "osSetRegionSunSettings(0, 0, 6.0)") }),

        new SunSettingsSection(
            "write-owner-wrap", Installed: true, SunSettingsStance.OwnerList, SunSettingsPart.Owner,
            Target: null, ParcelTarget: null, ExpectStop: false, WatchedSettings: true,
            UseEstateSunAfter: true, Terminated: null,
            new[] { SunSettingsWrite("write", "osSetRegionSunSettings(1, 1, 30.0)") }),

        new SunSettingsSection(
            "write-owner-refused", Installed: true, SunSettingsStance.OwnerList, SunSettingsPart.Stranger,
            Target: null, ParcelTarget: null, ExpectStop: true, WatchedSettings: true,
            UseEstateSunAfter: true,
            Terminated: "OSSL Permission Error: osSetRegionSunSettings permission denied",
            new[] { SunSettingsWrite("write", "osSetRegionSunSettings(1, 0, 6.0)") }),

        new SunSettingsSection(
            "switch-off", Installed: true, SunSettingsStance.SwitchOff, SunSettingsPart.Owner,
            Target: null, ParcelTarget: null, ExpectStop: true, WatchedSettings: false,
            UseEstateSunAfter: null,
            Terminated: "OSSL Permission Error: All unsafe OSSL funtions disabled",
            new[] { SunSettingsRead("hour", "osGetCurrentSunHour()", 0f) }),
    };

    private static IEnumerable<(string Name, string Text)> SunSettingsInputFiles()
    {
        foreach (SunSettingsSection section in SunSettingsSections())
            yield return ("sun-settings-" + section.Name + ".lsl", SunSettingsSource(section.Cases));

        yield return ("sun-settings-cases.txt", SunSettingsCaseText());
    }

    // ── The run ──────────────────────────────────────────────────────────────

    private static string RunSunSettings(string revision, bool yengine)
    {
        Require(!yengine, "the sun settings recording runs Phlox only, and YEngine is up on the scene");
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        foreach (SunSettingsSection section in SunSettingsSections())
            sb.Append(RunSunSettingsSection(section));

        return sb.ToString();
    }

    /// <summary>One section's whole run: its rig, its script and the lines it leaves.</summary>
    private static StringBuilder RunSunSettingsSection(SunSettingsSection section)
    {
        using var h = new SchedulerHarness(
            cfg => SunSettingsConfigure(cfg, section.Stance), withYEngine: false);
        RequireEngines(h, false);

        SunSettingsRig rig = SunSettingsSetup(h, section);

        var sb = new StringBuilder();
        Line(sb, "section " + section.Name);
        Line(sb, "engine " + h.Engine.Name);
        Require(h.Engine.Name == "InWorldz.Phlox", "the recording ran on " + h.Engine.Name);
        Line(sb, "ossl " + SunSettingsStanceText(section.Stance));
        Line(sb, "module " + (section.Installed ? "installed" : "none"));
        Line(sb, "region-day-length " + rig.Region.DayLength.ToString(CultureInfo.InvariantCulture));
        // A frozen section's offset is solved from `now`, so it rides the `clock `
        // line at the tail and not a plain line here: `verify` compares every
        // line that is not `clock ` byte for byte, and an offset written here
        // would differ on every re-record (`Sets/ApparentTime.cs` 384-390).
        if (section.Target == null)
            Line(sb, "region-day-offset " + rig.Region.DayOffset.ToString(CultureInfo.InvariantCulture));
        Line(sb, "parcel-day-length " + rig.Parcel.DayLength.ToString(CultureInfo.InvariantCulture));
        if (section.ParcelTarget == null)
            Line(sb, "parcel-day-offset " + rig.Parcel.DayOffset.ToString(CultureInfo.InvariantCulture));
        if (section.ParcelTarget != null)
            Line(sb, "parcel-environment-frozen-target " + F(section.ParcelTarget.Value));
        var bands = rig.Channel.Bands();
        Require(bands.Count == 2, $"the recorded channel serves {bands.Count} bands, not two");
        Line(sb, SunSettingsBandLine("band-a", bands[0], section.ParcelTarget == null ? "parcel" : "frozen"));
        Line(sb, SunSettingsBandLine("band-b", bands[1], "none"));
        Line(sb, "band-a-land-object-is-stable "
            + (ReferenceEquals(rig.Channel.GetLandObject(SunSettingsAtParcel.X, SunSettingsAtParcel.Y), rig.BandA)
                ? "true" : "false"));
        Require(ReferenceEquals(rig.Channel.GetLandObject(SunSettingsAtParcel.X, SunSettingsAtParcel.Y), rig.BandA),
            "the channel answers a fresh land object per lookup, so a band cannot hold a state between two reads");
        Line(sb, "module-land-channel-is-the-scene-object true");
        Line(sb, "part-owner " + rig.Part.OwnerID.ToString());
        Line(sb, "part-position " + V(rig.Part.AbsolutePosition));
        Require(rig.Part.AbsolutePosition == rig.At,
            "the part did not take the position the band lookup and `GetDayLength` read");

        // The three region-settings words either side of the run, for the five
        // sections that call a write. They are read before the rez because the
        // rez is what runs the script.
        bool useBefore = h.Scene.RegionInfo.RegionSettings.UseEstateSun;
        bool fixedBefore = h.Scene.RegionInfo.RegionSettings.FixedSun;
        double positionBefore = h.Scene.RegionInfo.RegionSettings.SunPosition;

        // The instant the frozen sections read, either side of the run.
        double before = section.Target == null ? 0.0 : Util.UnixTimeSinceEpochSecs();
        if (section.Target != null)
            RequireFrozen(section.Target.Value, rig.Module.GetRegionDayFractionTime(), section.Name);

        string source = SunSettingsSource(section.Cases);
        // The compiler's own verdict, before the rez: a script that does not
        // compile never reaches an interpreter and the loader drops the load to
        // the engine's log, which the run cannot see (`Sets/Environment.cs`
        // 989-997).
        var compiler = PhloxCompiler.Compile(source);
        Require(!compiler.HasErrors(), $"the {section.Name} script does not compile: {compiler.Report}");

        int sayFrom = h.SaidOn.Count;
        int zeroBefore = h.SaidOn.Count(pair => pair.Channel == 0);
        UUID item = h.RezScriptInto(rig.Part, source);
        var tap = new EventTap(h, item);
        if (section.ExpectStop)
        {
            Require(
                tap.PumpUntil(() => h.RunStateOf(item) == "Killed", Cap),
                $"the {section.Name} script did not stop: " + h.Diagnose(item));
        }
        else
        {
            Require(
                tap.PumpUntil(
                    () => h.SaidOn.Count(pair => pair.Channel == 0) >= zeroBefore + section.Cases.Length
                        && h.RunStateOf(item) == "Waiting",
                    Cap),
                "the " + section.Name + " script did not settle: " + h.Diagnose(item));
            tap.PumpFor(TimeSpan.FromMilliseconds(200));
            Require(h.RunStateOf(item) == "Waiting",
                "the " + section.Name + " script is " + h.RunStateOf(item));
        }

        if (section.Target != null)
            RequireFrozen(section.Target.Value, rig.Module.GetRegionDayFractionTime(), section.Name);

        var said = h.SaidOn.Skip(sayFrom).ToArray();
        var spoken = said.Where(pair => pair.Channel == 0).ToArray();
        var deaths = said.Where(pair => pair.Channel != 0).ToArray();
        if (section.ExpectStop)
        {
            Require(spoken.Length == 0,
                $"the {section.Name} script said {spoken.Length} channel-0 lines before the gate stopped it, "
                    + "so the call it died on is not the one this section names");
            Require(deaths.Length <= 1,
                $"the {section.Name} script's run left {deaths.Length} debug-channel lines, not one");
            foreach ((int channel, string message) in deaths)
            {
                Require(channel == 2147483647,
                    $"the {section.Name} script died on channel {channel.ToString(CultureInfo.InvariantCulture)}");
                Require(
                    message.StartsWith("Script error: Script ", StringComparison.Ordinal)
                        && message.Contains(" encountered a problem and was stopped: OSSL Permission Error: ",
                            StringComparison.Ordinal),
                    $"the {section.Name} script's death line is not the gate's refusal: {message}");
            }
        }
        else
        {
            Require(deaths.Length == 0,
                $"the {section.Name} script left {deaths.Length} debug-channel lines");
            Require(spoken.Length == section.Cases.Length,
                $"the {section.Name} script said {spoken.Length} channel-0 lines, not {section.Cases.Length}");
        }

        foreach (SunSettingsCase case_ in section.Cases)
        {
            if (case_.Expected != null && !section.ExpectStop)
                SunSettingsRequireSaid(h, section.Name, case_);
        }

        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
        foreach (SunSettingsCase case_ in section.Cases)
        {
            Line(sb, "case " + case_.Name + " " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(case_.Statements))));
        }

        foreach ((int channel, string message) in spoken)
        {
            Line(sb, "said " + channel.ToString(CultureInfo.InvariantCulture) + " "
                + Hex(Encoding.UTF8.GetBytes(message)));
        }

        Line(sb, "death " + deaths.Length.ToString(CultureInfo.InvariantCulture)
            + (deaths.Length == 0 ? string.Empty : " " + deaths[0].Channel.ToString(CultureInfo.InvariantCulture)));

        if (section.WatchedSettings)
        {
            var after = h.Scene.RegionInfo.RegionSettings;
            Require(useBefore, "the rig's region did not ship `UseEstateSun` true, so the write has nothing to move");
            Require(
                after.UseEstateSun == section.UseEstateSunAfter,
                $"the {section.Name} write left `UseEstateSun` at {after.UseEstateSun}, and this section "
                    + $"requires {(section.UseEstateSunAfter == true ? "true" : "false")}: the bit the call moves "
                    + "is the only observable the write has, because `FixedSun` and `SunPosition` are dead setters");
            Line(sb, "region-settings-before " + SunSettingsWords(useBefore, fixedBefore, positionBefore));
            Line(sb, "region-settings-after " + SunSettingsWords(after.UseEstateSun, after.FixedSun, after.SunPosition));
            Require(
                fixedBefore == after.FixedSun && positionBefore == after.SunPosition,
                "the two dead setters moved, so `RegionSettings.FixedSun` and `.SunPosition` are no longer "
                    + "constant getters over empty setters and this file's header is stale");
        }

        Line(sb, "state " + h.RunStateOf(item));
        string status = h.StatusOf(item);
        if (section.Terminated != null)
        {
            // The gate's words, verbatim, out of the scheduler's own status
            // record and not out of the death line: the death line carries the
            // rez's random asset id and cannot be recorded whole, while
            // `terminated=` carries the message alone (`SchedulerHarness.cs`
            // 347-353).
            Require(
                status.Contains("terminated=" + section.Terminated, StringComparison.Ordinal),
                $"the {section.Name} section's status does not carry the gate's own text: {status}");
        }

        Line(sb, "status " + status);
        Line(sb, "on-run-queue " + (h.IsOnRunQueue(item) ? "true" : "false"));
        Line(sb, "queue " + tap.Queue().Count);

        if (section.Target != null)
        {
            Line(sb, "clock t " + SunSettingsInstant(before) + " " + SunSettingsInstant(Util.UnixTimeSinceEpochSecs())
                + " target " + F(section.Target.Value)
                + " day-offset " + rig.Region.DayOffset.ToString(CultureInfo.InvariantCulture)
                + (rig.ParcelFrozen == null
                    ? string.Empty
                    : " parcel-day-offset " + rig.Parcel.DayOffset.ToString(CultureInfo.InvariantCulture)));
        }

        return sb;
    }

    // ── The rig ──────────────────────────────────────────────────────────────

    private readonly record struct SunSettingsRig(
        EnvironmentModule Module,
        ViewerEnvironment Region,

        /// <summary>The environment band a carries: the frozen one when the section froze it.</summary>
        ViewerEnvironment Parcel,

        /// <summary>Non-null only where the section froze band a's clock.</summary>
        ViewerEnvironment ParcelFrozen,
        ParcelLandChannel Channel,
        ILandObject BandA,
        ILandObject BandB,
        SceneObjectPart Part,
        Vector3 At);

    /// <summary>
    /// The scene this row reads: the two bands, the two day cycles, the module,
    /// the reflection install of the land channel and the one part the section
    /// runs in. Everything it depends on is required here, before a line is
    /// written, so a pin that grows the module a land channel of its own or a
    /// scene that stops resolving the module fails the run rather than recording
    /// a line the rig can no longer produce.
    /// </summary>
    private static SunSettingsRig SunSettingsSetup(SchedulerHarness h, SunSettingsSection section)
    {
        Require(
            h.Scene.RegionInfo != null,
            "the harness scene carries no RegionInfo, so AddRegion cannot read the region id");

        // The land channel, over the harness's own. `SceneHelpers.SetupScene`
        // installs a `TestLandChannel` whose `GetLandObject` answers a fresh
        // default `LandData` for every position, so neither a parcel's
        // environment nor its owner could be read back.
        var channel = new ParcelLandChannel(h.Scene);
        channel.Add(0, 128, SunSettingsParcelA, SunSettingsOwner, UUID.Zero, false,
            SunSettingsScripts, "q520-parcel");
        channel.Add(128, 256, SunSettingsParcelB, SunSettingsStranger, UUID.Zero, false,
            SunSettingsScripts, "q520-other");
        h.Scene.LandChannel = channel;
        Require(
            ReferenceEquals(h.Scene.LandChannel, channel),
            "the scene did not take the recorded land channel");

        ViewerEnvironment region = section.Target == null
            ? new ViewerEnvironment
            {
                DayLength = SunSettingsRegionDayLength,
                DayOffset = SunSettingsRegionDayOffset,
            }
            : SunSettingsFrozen(section.Target.Value);
        ViewerEnvironment parcel = new()
        {
            DayLength = SunSettingsParcelDayLength,
            DayOffset = SunSettingsParcelDayOffset,
        };
        ViewerEnvironment parcelFrozen = section.ParcelTarget == null
            ? null
            : SunSettingsFrozen(section.ParcelTarget.Value);
        h.Scene.RegionEnvironment = region;

        EnvironmentModule module = null;
        IEnvironmentModule api = null;
        if (section.Installed)
        {
            // The module, registered the way Q803 registers it and not through
            // `SetupSceneModules`, whose `RegionLoaded` pass would disable it
            // for want of an `IEstateModule` and null the region environment set
            // above (`Sets/Environment.cs` 789-792).
            var config = new IniConfigSource();
            config.AddConfig("ClientStack.LindenCaps").Set("Cap_EnvironmentSettings", "localhost");
            module = new EnvironmentModule();
            module.Initialise(config);
            module.AddRegion(h.Scene);
            api = h.Scene.RequestModuleInterface<IEnvironmentModule>();
            Require(api != null, "the scene does not resolve the IEnvironmentModule the module registered");
            Require(
                ReferenceEquals(api, module),
                "the scene resolved a different IEnvironmentModule than the one it registered");

            // The one field `RegionLoaded` would have assigned, and the only
            // statement in the file that writes it: without it `GetEnvironment`
            // dereferences a null channel at 999 — the position form
            // `GetDayLength` calls at 1101 — and the `day_length` read answers a
            // null dereference instead of a number.
            var field = typeof(EnvironmentModule).GetField(
                "m_landChannel", BindingFlags.NonPublic | BindingFlags.Instance);
            Require(
                field != null,
                "EnvironmentModule carries no m_landChannel field, so the rig cannot install the land "
                    + "channel the way RegionLoaded would and the position forms answer a null dereference");
            field.SetValue(module, h.Scene.LandChannel);
            Require(
                ReferenceEquals(field.GetValue(module), h.Scene.LandChannel),
                "the module did not take the recorded land channel");
        }
        else
        {
            Require(
                h.Scene.RequestModuleInterface<IEnvironmentModule>() is null,
                "the section installs no module but the scene resolves one, so its answers are not the "
                    + "no-module ones");
        }

        ILandObject bandA = channel.GetLandObject(SunSettingsAtParcel.X, SunSettingsAtParcel.Y);
        ILandObject bandB = channel.GetLandObject(SunSettingsAtRegion.X, SunSettingsAtRegion.Y);
        Require(bandA != null && bandA.LandData != null,
            "the channel answers no parcel at the band-a read position");
        Require(bandB != null && bandB.LandData != null,
            "the channel answers no parcel at the band-b read position");
        bandA.LandData.Environment = parcelFrozen ?? parcel;
        Require(
            bandB.LandData.Environment == null,
            "band b carries an environment of its own, so the fall-through at 1003 has no case");
        Require(
            channel.GetLandObject(SunSettingsAtOutside.X, SunSettingsAtOutside.Y) == null,
            "the channel answers a parcel past both bands, so the no-parcel arm at 1003 has no case");
        if (section.Installed)
        {
            Require(
                ReferenceEquals(module.GetRegionEnvironment(), region),
                "GetRegionEnvironment answered an environment other than the one the scene carries");
        }

        (UUID owner, UUID key, string name, Vector3 at) = SunSettingsPartOf(section.Part);
        SceneObjectPart part = SunSettingsAddPart(h, owner, key, name, at);

        // `Parcel` is the environment band a actually carries, frozen or not, so
        // the head's `parcel-day-length` and `parcel-day-offset` lines name the
        // numbers `GetEnvironment` reads at 1001 and not the ones the rig
        // happened to build.
        return new SunSettingsRig(
            module, region, parcelFrozen ?? parcel, parcelFrozen, channel, bandA, bandB, part, at);
    }

    /// <summary>
    /// The part the script runs in, owned by <paramref name="owner"/> and rezzed
    /// at <paramref name="at"/>, built the way every recording set's is so the
    /// answers carry the owner the gate's `Allow_` uuid arm reads at `OsslGate.cs`
    /// 217, the position `GetDayLength` looks up at 1099-1102, and the position
    /// `m_host == null` at 13574 is false for.
    /// </summary>
    private static SceneObjectPart SunSettingsAddPart(
        SchedulerHarness h, UUID owner, UUID key, string name, Vector3 at)
    {
        var part = new SceneObjectPart(owner, PrimitiveBaseShape.Default, Vector3.Zero,
            Quaternion.Identity, Vector3.Zero)
        {
            Name = name,
            UUID = key,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = at;
        Require(h.Scene.GetSceneObjectPart(part.LocalId) != null,
            "the scene does not resolve the script's part");
        Require(part.AbsolutePosition == at,
            "the part did not take the position the band lookup and `GetDayLength` read");
        return part;
    }

    /// <summary>
    /// An environment frozen at <paramref name="target"/>: the day length every
    /// frozen section shares and the offset that puts `now + DayOffset` at
    /// `target * DayLength`. Q547's midnight arm, for the reason its own constant
    /// gives: zero is reached through the clamp's lower arm and not through an
    /// exact zero, and the arm has to be chosen before `now` is read.
    /// </summary>
    private static ViewerEnvironment SunSettingsFrozen(float target)
    {
        double now = Util.UnixTimeSinceEpochSecs();
        double want = target == 0.0f ? -SunSettingsMidnightMargin : (double)target * SunSettingsFrozenDayLength;
        long offset = target == 0.0f
            ? -(long)Math.Floor(now) - (long)SunSettingsMidnightMargin
            : (long)Math.Round(want - now, MidpointRounding.AwayFromZero);
        Require(
            offset >= int.MinValue && offset <= int.MaxValue,
            $"the offset {offset} for target {F(target)} does not fit DayOffset, an int");
        return new ViewerEnvironment { DayLength = SunSettingsFrozenDayLength, DayOffset = (int)offset };
    }

    // ── The recorded lines ───────────────────────────────────────────────────

    /// <summary>
    /// One script: `ExactText`'s two renderers and then one group of statements
    /// per case, in order. The renderers are here and not per case because a C#
    /// block cannot declare one name twice.
    /// </summary>
    private static string SunSettingsSource(SunSettingsCase[] cases)
    {
        var sb = new StringBuilder(ExactText);
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (SunSettingsCase case_ in cases) sb.Append(case_.Statements).Append('\n');
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    /// <summary>Every section's cases, tab separated: section, name, statements.</summary>
    private static string SunSettingsCaseText()
    {
        var sb = new StringBuilder();
        foreach (SunSettingsSection section in SunSettingsSections())
        {
            foreach (SunSettingsCase case_ in section.Cases)
            {
                sb.Append(section.Name).Append('\t')
                    .Append(case_.Name).Append('\t')
                    .Append(case_.Statements.Replace("\n        ", " | ")).Append('\n');
            }
        }

        return sb.ToString();
    }

    /// <summary>
    /// One said line's exact text and a requirement that it is the float this
    /// file's table says the pin answers, so a pin that moves an answer fails
    /// `generate` rather than committing a new number. The name must not be a
    /// prefix of another's followed by a space, and the count requirement below
    /// is what catches it if it ever is.
    /// </summary>
    private static void SunSettingsRequireSaid(SchedulerHarness h, string section, SunSettingsCase case_)
    {
        string prefix = case_.Name + " ";
        string[] matches = h.SaidOn
            .Where(s => s.Channel == 0 && s.Message.StartsWith(prefix, StringComparison.Ordinal))
            .Select(s => s.Message)
            .ToArray();
        Require(matches.Length == 1,
            $"the {section} script said {matches.Length} lines beginning '{prefix}'");
        float got = ParseExactText(matches[0][prefix.Length..]);
        Require(
            FloatBits(got) == FloatBits(case_.Expected.Value),
            $"the {section} section answered {F(got)} from '{matches[0]}' and not the "
                + $"{F(case_.Expected.Value)} the pin gives");
    }

    /// <summary>One `band-<name>` line, in the shape Q462's and Q521's sets use.</summary>
    private static string SunSettingsBandLine(
        string name, (int MinX, int MaxX, LandData Data) band, string environment)
    {
        var data = band.Data;
        return name + " "
            + band.MinX.ToString(CultureInfo.InvariantCulture) + " "
            + band.MaxX.ToString(CultureInfo.InvariantCulture) + " "
            + data.GlobalID.ToString() + " "
            + data.OwnerID.ToString() + " "
            + data.GroupID.ToString() + " "
            + (data.IsGroupOwned ? "true" : "false") + " "
            + data.Flags.ToString(CultureInfo.InvariantCulture) + " "
            + environment;
    }

    /// <summary>The three region-settings words, as one `region-settings-` line's tail.</summary>
    private static string SunSettingsWords(bool useEstateSun, bool fixedSun, double sunPosition)
        => "use-estate-sun " + (useEstateSun ? "true" : "false")
            + " fixed-sun " + (fixedSun ? "true" : "false")
            + " sun-position " + sunPosition.ToString("R", CultureInfo.InvariantCulture);

    private static string SunSettingsInstant(double value) => value.ToString("R", CultureInfo.InvariantCulture);
}