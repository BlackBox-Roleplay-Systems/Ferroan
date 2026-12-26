// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// environment-module.txt: Q803's oracle seam — the pin's own EnvironmentModule
// registered on a harness scene and read through IEnvironmentModule, with the
// clock instant recorded beside each answer.
//
// The row's ground (3) measured that no recording set registers an
// IEnvironmentModule and that no file under Sets/ names EnvironmentModule or
// WindModule at all, and that the assembly carrying it is not missing:
// ScriptOracle.csproj references OpenSim.Tests.Common, whose own project file
// references OpenSim.Region.CoreModules, so EnvironmentModule.cs (48) flows in
// through that reference and the obstacle is the registration and not the build
// graph. This is the registration, and it is the shape RemoteData.cs gives the
// pin's XMLRPCModule: a private IniConfigSource carrying the one key the
// module's Initialise gates on, Initialise then AddRegion, and the lookup
// required. RegionLoaded is never called — 118-134 would disable the module
// outright when the scene carries no IEstateModule or no IEventQueue, and
// neither the getters this set reads nor the registration it proves needs
// either.
//
// Five sections:
//
// - registration: the gate and the resolution. A cap that is not "localhost"
//   leaves Enabled false (83-89) and AddRegion registers nothing (110-111), so
//   the lookup is required null first; then the pin's own value enables the
//   module, AddRegion registers IEnvironmentModule (113-115) and the scene is
//   required to answer with that same instance and not another. No `engine`
//   line: the set runs no script, so the engine has no bearing on any value
//   below it and recording it would move the file under --yengine for nothing.
// - region-environment: the two day-cycle words the rig sets on the scene, the
//   way StoreOnRegion sets Scene.RegionEnvironment (Scene.cs 2299). Neither is
//   the pin's field initialiser (ViewerEnvironment.cs 79-80: 14400 and 57600),
//   so a module that answered from a default instead of the scene's row reads
//   numbers no other line in the file carries. The parcel pair is the second
//   environment GetDayFractionTime takes, the shape a parcel with its own
//   environment gives.
// - deterministic: what the module answers with no clock. GetRegionDayLength
//   and GetRegionDayOffset (1063-1072) through the interface, required equal to
//   the words the rig set and to the scene's own object, and the four
//   GetDefaultAsset answers (846-855): sky at 0, water at 1, day at 2 and the
//   nil UUID for anything else, which are the module's three static readonly
//   asset ids (65, 67, 69) and are the pin's own, not the rig's.
// - day-fraction-region and day-fraction-parcel: GetRegionDayFractionTime
//   (1021-1024) and GetDayFractionTime over the parcel environment (1013-1018),
//   each as one `clock` line carrying the two instants the pin's own clock read
//   either side of the call and the answer between them.
//
// **Why the clock lines and not verdicts.** GetDayFractionTime reads
// Util.UnixTimeSinceEpochSecs (Util.cs 1136-1140) inside the method and there
// is no seam to inject, so the answer cannot be fixed by the rig; the pin's own
// engine clock does have one (Clock.SetSourceForTesting, which the `time` set
// freezes) but it is not the clock this method reads. The `time` set's answer
// to that shape is verdicts — five "true" lines, never the clock's values — and
// the row's own note records that verdicts "prove only the wiring". Q803's
// manager chose the other shape: record the instant beside each answer and have
// the replay use it, so the arithmetic is compared at the pin's own time. The
// recording therefore carries `clock t <before> <after> answer <value>`, the
// two instants read through the pin's own Util.UnixTimeSinceEpochSecs either
// side of the call, and the tool masks every `clock ` line to `clock *` on both
// sides before it compares (`ClockRecorded`), so `verify` proves the recording's
// structure and everything that is not the clock. The arithmetic itself is the
// replay's: crates/ferroan-scene/tests/environment_module_recording.rs
// recomputes ((t + DayOffset) % DayLength) / DayLength, clamped, at both
// recorded instants through Ferroan's own port and requires the recorded answer
// inside that window. The window is a microsecond wide against a day length of
// 7200 s, so it moves the fraction by about 1.4e-10 and a float32 cannot
// represent the difference: the check is an exact equality unless the window
// straddles a wrap, and any other day length, offset or clamp fails it.
//
// The tool also requires its own arithmetic here before it writes, the shape
// the `time` set's wall-getters section uses: the answer must fall inside the
// window the run's own two instants give, and the two instants must be no more
// than a second apart, so a stalled run fails rather than recording a window
// wide enough to admit anything.

using Nini.Config;
using OpenSim.Region.CoreModules.World.LightShare;
using OpenSim.Region.Framework.Interfaces;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class EnvironmentModuleSet : RecordingSet
    {
        public override string Name => "environment-module";

        public override string Record(string revision, bool yengine) =>
            RunEnvironmentModule(revision, yengine);

        /// <summary>
        /// The recording carries the instants the pin's clock read beside each
        /// answer, and that clock has no seam, so the tool masks every `clock `
        /// line on both sides before it compares and the replay checks the
        /// arithmetic at the recorded instant.
        /// </summary>
        public override bool ClockRecorded => true;
    }

    // The two day cycles the rig sets. Neither is ViewerEnvironment.cs 79-80's
    // initialiser, so the deterministic section cannot be answered by a default.
    private const int EnvironmentRegionDayLength = 7200;
    private const int EnvironmentRegionDayOffset = 1800;
    private const int EnvironmentParcelDayLength = 86400;
    private const int EnvironmentParcelDayOffset = 43200;

    private static string RunEnvironmentModule(string revision, bool yengine)
    {
        using var h = new SchedulerHarness(withYEngine: yengine);
        Require(
            h.Scene.RegionInfo != null,
            "the harness scene carries no RegionInfo, so AddRegion cannot read the region id");

        // The gate, first: a cap that is not the pin's value leaves the module
        // disabled and AddRegion (110-111) registers nothing, so the lookup is
        // null. This runs before the enabled registration on the same scene,
        // because SceneBase.RegisterModuleInterface keeps the first
        // registration and replaces none.
        var other = new IniConfigSource();
        other.AddConfig("ClientStack.LindenCaps").Set("Cap_EnvironmentSettings", "remote");
        var disabled = new EnvironmentModule();
        disabled.Initialise(other);
        disabled.AddRegion(h.Scene);
        Require(
            h.Scene.RequestModuleInterface<IEnvironmentModule>() is null,
            "a cap that is not localhost registered the environment module, so the section cannot say which side of the gate it ran on");

        var config = new IniConfigSource();
        config.AddConfig("ClientStack.LindenCaps").Set("Cap_EnvironmentSettings", "localhost");
        var module = new EnvironmentModule();
        module.Initialise(config);
        module.AddRegion(h.Scene);
        IEnvironmentModule iface = h.Scene.RequestModuleInterface<IEnvironmentModule>();
        Require(iface != null, "the scene does not resolve the IEnvironmentModule the module registered");
        Require(
            ReferenceEquals(iface, module),
            "the scene resolved a different IEnvironmentModule than the one it registered");

        var region = new ViewerEnvironment
        {
            DayLength = EnvironmentRegionDayLength,
            DayOffset = EnvironmentRegionDayOffset,
        };
        h.Scene.RegionEnvironment = region;
        var parcel = new ViewerEnvironment
        {
            DayLength = EnvironmentParcelDayLength,
            DayOffset = EnvironmentParcelDayOffset,
        };

        Require(iface.GetRegionDayLength() == EnvironmentRegionDayLength, "GetRegionDayLength did not answer the scene's region environment");
        Require(iface.GetRegionDayOffset() == EnvironmentRegionDayOffset, "GetRegionDayOffset did not answer the scene's region environment");
        Require(
            ReferenceEquals(iface.GetRegionEnvironment(), region),
            "GetRegionEnvironment answered an environment other than the one the scene carries");

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        Line(sb, "section registration");
        Line(sb, "module-name " + module.Name);
        Require(module.Name == "EnvironmentModule", $"the module's name is {module.Name}, not the pin's");
        Line(sb, "interface-resolved true");
        Line(sb, "interface-is-the-module true");
        Line(sb, "cap-localhost-registers true");
        Line(sb, "cap-other-registers-nothing true");

        Line(sb, "section region-environment");
        Line(sb, "region-day-length " + EnvironmentRegionDayLength.ToString(CultureInfo.InvariantCulture));
        Line(sb, "region-day-offset " + EnvironmentRegionDayOffset.ToString(CultureInfo.InvariantCulture));
        Line(sb, "parcel-day-length " + EnvironmentParcelDayLength.ToString(CultureInfo.InvariantCulture));
        Line(sb, "parcel-day-offset " + EnvironmentParcelDayOffset.ToString(CultureInfo.InvariantCulture));

        Line(sb, "section deterministic");
        Line(sb, "region-day-length-answer " + iface.GetRegionDayLength().ToString(CultureInfo.InvariantCulture));
        Line(sb, "region-day-offset-answer " + iface.GetRegionDayOffset().ToString(CultureInfo.InvariantCulture));
        Line(sb, "default-asset-0 " + iface.GetDefaultAsset(0));
        Line(sb, "default-asset-1 " + iface.GetDefaultAsset(1));
        Line(sb, "default-asset-2 " + iface.GetDefaultAsset(2));
        Line(sb, "default-asset-3 " + iface.GetDefaultAsset(3));

        // The two clock windows. Each reads the pin's own clock either side of
        // the call, so the recording carries the instant the answer was taken
        // at and the replay can compare the arithmetic there.
        Line(sb, "section day-fraction-region");
        Line(sb, EnvironmentModuleClock(
            () => iface.GetRegionDayFractionTime(),
            EnvironmentRegionDayLength, EnvironmentRegionDayOffset));
        Line(sb, "section day-fraction-parcel");
        Line(sb, EnvironmentModuleClock(
            () => module.GetDayFractionTime(parcel),
            EnvironmentParcelDayLength, EnvironmentParcelDayOffset));

        return sb.ToString();
    }

    /// <summary>
    /// One `clock t &lt;before&gt; &lt;after&gt; answer &lt;value&gt;` line: the read
    /// either side of <paramref name="read"/> through the pin's own
    /// `Util.UnixTimeSinceEpochSecs` (Util.cs 1136-1140), the answer between
    /// them, and the two requirements that make the window worth recording —
    /// the answer inside it, on the tool's own reading of 1013-1018, and the
    /// two instants no more than a second apart.
    /// </summary>
    private static string EnvironmentModuleClock(
        Func<float> read, int dayLength, int dayOffset)
    {
        double before = Util.UnixTimeSinceEpochSecs();
        float answer = read();
        double after = Util.UnixTimeSinceEpochSecs();

        // The window is taken in `float`, the width the answer has. The pin
        // clamps a double and then casts (1017's `(float)Utils.Clamp(...)`), so
        // comparing its answer against a double bound would ask a float to sit
        // inside an interval it cannot represent: measured, the answer 0.49609512
        // fell outside the double window [0.4960951247590559, 0.49609512522264765]
        // its own instant gave, by the 1e-9 the cast had already thrown away.
        float low = (float)EnvironmentModuleDayFraction(before, dayLength, dayOffset);
        float high = (float)EnvironmentModuleDayFraction(after, dayLength, dayOffset);
        Require(
            after - before <= 1.0,
            $"the two clock reads straddled {after - before} s, so the window would admit almost any answer");
        Require(
            high >= low
                ? answer >= low && answer <= high
                : answer >= low || answer <= high,
            $"the answer {answer} is outside the window [{low}, {high}] the two instants {before}..{after} give");

        return "clock t "
            + before.ToString("R", CultureInfo.InvariantCulture)
            + " "
            + after.ToString("R", CultureInfo.InvariantCulture)
            + " answer "
            + F(answer);
    }

    /// <summary>
    /// `GetDayFractionTime`'s arithmetic (EnvironmentModule.cs 1013-1018) on
    /// the tool's side of the comparison, written out rather than called: the
    /// clamp is OpenMetaverse's `Utils.Clamp(double, double, double)` shape —
    /// `(value &lt; max) ? (value &gt; min ? value : min) : max` — and NaN
    /// answers the max, which is what a zero day length reaches.
    /// </summary>
    private static double EnvironmentModuleDayFraction(double now, int dayLength, int dayOffset)
    {
        double dayfrac = dayLength;
        dayfrac = ((now + dayOffset) % dayfrac) / dayfrac;
        return dayfrac < 1 ? (dayfrac > 0 ? dayfrac : 0) : 1;
    }
}
