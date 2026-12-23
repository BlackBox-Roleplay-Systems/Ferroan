// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// sun-moon-day.txt: Q461's oracle seam — the pin's own EnvironmentModule on a
// harness scene, read the way the row's fifteen LSL bodies read it, over a
// region environment and a parcel environment that carry their own day cycles.
//
// The rig is Q803's (`Sets/EnvironmentModule.cs`), and for the reason Q803
// measured: the module is reached by a private IniConfigSource carrying the one
// key `Initialise` gates on (76-92, `Cap_EnvironmentSettings` compared against
// `localhost` at 83), then `Initialise`, then `AddRegion` (108-116), and the
// lookup is required. The cap gate itself is Q803's section and is not repeated
// here. **`RegionLoaded` is never called**, and that is the one thing this set
// adds to Q803's disclosure: it is what puts the six position forms out of the
// rig's reach, and the set measures that rather than assuming it.
//
// Eight sections:
//
// - rig: the two day cycles the set puts on the scene and beside the module, a
//   third environment whose day length is zero, the three altitudes every
//   direction is read at, the pin's own `Altitudes` thresholds beside them
//   (`ViewerEnvironment.cs` 83: 1000, 2000 and 3000, public), and the measured
//   reach of the six position forms. Neither day cycle is the pin's field
//   initialiser (`ViewerEnvironment.cs` 79-80: 14400 and 57600), so a module
//   answering from a default instead of the rig's row reads numbers no other
//   line in the file carries.
// - region-day-cycle and parcel-day-cycle: the two day words through both
//   overloads the module carries — `GetRegionDayLength`/`GetRegionDayOffset`
//   (1063-1072), which read `GetRegionEnvironment()`, and `GetDayLength(env)`/
//   `GetDayOffset(env)` (1027-1035), which read the field of the environment
//   they are handed. The six position forms reach the second through
//   `GetEnvironment(pos)` (1099-1108), so the parcel's pair answered through the
//   field overload is the pair the position forms would answer for a parcel
//   carrying that environment, and the two sections differ by 86400-7200 and
//   43200-1800, which is what makes the region-versus-parcel split visible in
//   the file at all.
// - directions-region and directions-parcel: the four direction and rotation
//   getters over the three altitudes, both environments, as the bits the pin
//   answers. Every one is `Vector3.Zero` or `Quaternion.Identity`, and that is
//   the pin's answer and not the rig's poverty: `FindTrack` (573-593) walks
//   `Cycle.skyTrack0` and `Cycle.skyTracks`, `Cycle` is a **private** field
//   (`ViewerEnvironment.cs` 78) so the rig cannot install a track, `skyTrack0`
//   is an empty list and `skyTracks` is an array of three nulls
//   (`ViewerDaycycle.cs` 56-60), and `getPositions_sundir` (700-720) assigns
//   `Vector3.Zero` at 702 and returns false at 704-706 — **before it reads
//   `dayfrac` at 708** — while `getPositions_sunrot` (722-741) assigns
//   `Quaternion.Identity` at 724. `GetSunDir(env, altitude)` (1038-1042) ignores
//   that false and returns the `out` parameter, so the zero and the identity are
//   what the LSL bodies answer. The lines are recorded because they are the
//   bits: Ferroan's port answers `[0.0; 3]` and the identity through
//   `.unwrap_or`, and this is the pin's side of that equality, at three
//   altitudes and over both environments.
// - zero-day-length: `GetDayFractionTime` over an environment whose day length
//   is zero. `((now + offset) % 0) / 0` is NaN for every finite `now` and the
//   clamp answers the maximum, so the answer is `1.0f` at every instant and
//   needs no `clock` line — it is the one clock-independent number in the file
//   that the run's own clock cannot move.
// - day-fraction-region and day-fraction-parcel: Q803's `clock t <before>
//   <after> answer <value>` shape, one line each, because `GetDayFractionTime`
//   (1013-1018) reads `Util.UnixTimeSinceEpochSecs` inside the method and
//   `Util.cs` 1136-1140 reads `DateTime.UtcNow` directly. There is no seam: the
//   engine clock's `Clock.SetSourceForTesting` is not this clock, and the LSL
//   layer's own two time-of-day names read `DateTime.UtcNow.TimeOfDay` too
//   (1915-1919). `ClockRecorded` masks every `clock ` line on both sides before
//   the tool compares, so `verify` proves the recording's structure and
//   everything that is not the clock, and the replay proves the numbers.
//
// **What this set cannot carry, and why.** Three times of day. The day fraction
// is a function of the run's instant and the instant cannot be fixed, so a
// recording cannot hold three of them; the instants it does hold are recorded
// beside their answers and the replay — `crates/ferroan-scene/tests/
// sun_moon_day_recording.rs` — bounds the recorded answer inside Ferroan's own
// window at those two instants, then passes three named times of day over each
// recorded cycle to the module getters as their `now` argument. It freezes no
// clock and needs none: `get_day_fraction_time` takes `now` as a parameter
// precisely because the pin reads the clock inside the method, so the instant is
// the caller's and not the process's. `TerrainFrame::set_wallclock_override` is a
// different file's mechanism — `crates/ferroan-scene/src/frame/tests/
// sun_moon_day_replay.rs`, which fixes the instant for the fifteen LSL handlers.
// The wrap is asserted either side of `length - day_offset mod length` and is not
// one of the three: the parcel's middle lands on it (43200) and the region's does
// not (5400 against a middle of 3600). The six position forms through
// `GetEnvironment(pos)` (987-994, 996-1004) are the second: `m_landChannel` is
// declared at 58 and assigned only
// at 144 inside `RegionLoaded`, which disables the module outright unless the
// scene carries an `IEstateModule`, an `IEventQueue`, an asset service and a
// land channel (118-152). The harness scene carries the last two
// (`SceneHelpers.cs` 203 installs a `TestLandChannel`) and neither of the first
// two — no test common file registers an `IEstateModule` — so the position forms
// would answer a null dereference. The set probes that call and records the
// answer, and requires it, so a pin that grows the module a land channel fails
// `verify` here and the set is re-measured rather than left stale. The parcel's
// environment is therefore handed to the module the way Q803 hands it to
// `GetDayFractionTime`: as an explicit object, not as a row of a land channel.

using OpenSim.Region.CoreModules.World.LightShare;
using OpenSim.Region.Framework.Interfaces;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class SunMoonDaySet : RecordingSet
    {
        public override string Name => "sun-moon-day";

        public override string Record(string revision, bool yengine) =>
            RunSunMoonDay(revision, yengine);

        /// <summary>
        /// The recording carries the instants the pin's clock read beside each
        /// day fraction, and that clock has no seam, so the tool masks every
        /// `clock ` line on both sides before it compares and the replay checks
        /// the arithmetic at the recorded instant.
        /// </summary>
        public override bool ClockRecorded => true;
    }

    // The two day cycles the rig sets, Q803's own pair, and the third environment
    // whose day length is zero. Neither pair is ViewerEnvironment.cs 79-80's
    // initialiser, so the day-cycle sections cannot be answered by a default.
    private const int SunMoonDayRegionDayLength = 7200;
    private const int SunMoonDayRegionDayOffset = 1800;
    private const int SunMoonDayParcelDayLength = 86400;
    private const int SunMoonDayParcelDayOffset = 43200;

    /// <summary>
    /// The three altitudes every direction is read at: below the pin's first
    /// threshold, between two of them, and above all three, so `FindTrack`'s two
    /// routes (573-593) are both walked. All three answer the same way on this
    /// rig, which is the measurement — the track is absent at every altitude, not
    /// merely at one.
    /// </summary>
    private static readonly float[] SunMoonDayAltitudes = { 500f, 1500f, 3500f };

    private static string RunSunMoonDay(string revision, bool yengine)
    {
        using var h = new SchedulerHarness(withYEngine: yengine);
        Require(
            h.Scene.RegionInfo != null,
            "the harness scene carries no RegionInfo, so AddRegion cannot read the region id");

        var config = new IniConfigSource();
        config.AddConfig("ClientStack.LindenCaps").Set("Cap_EnvironmentSettings", "localhost");
        var module = new EnvironmentModule();
        module.Initialise(config);
        module.AddRegion(h.Scene);
        IEnvironmentModule iface = h.Scene.RequestModuleInterface<IEnvironmentModule>();
        Require(iface != null, "the scene does not resolve the IEnvironmentModule the module registered");

        var region = new ViewerEnvironment
        {
            DayLength = SunMoonDayRegionDayLength,
            DayOffset = SunMoonDayRegionDayOffset,
        };
        h.Scene.RegionEnvironment = region;
        var parcel = new ViewerEnvironment
        {
            DayLength = SunMoonDayParcelDayLength,
            DayOffset = SunMoonDayParcelDayOffset,
        };
        var zero = new ViewerEnvironment { DayLength = 0, DayOffset = 0 };

        Require(
            ReferenceEquals(iface.GetRegionEnvironment(), region),
            "GetRegionEnvironment answered an environment other than the one the scene carries");

        // The rig's reach, measured. This runs before anything is written, so a
        // pin that hands the module a land channel fails the run rather than
        // recording a line the rig can no longer produce.
        string positionForms = SunMoonDayPositionForms(iface);
        Require(
            positionForms == "null-land-channel",
            $"the six position forms answered '{positionForms}': the module now reaches a land channel, "
                + "so this set must be re-measured to record them instead of the ViewerEnvironment overloads");

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        Line(sb, "section rig");
        Line(sb, "module-name " + module.Name);
        Require(module.Name == "EnvironmentModule", $"the module's name is {module.Name}, not the pin's");
        Line(sb, "region-day-length " + SunMoonDayRegionDayLength.ToString(CultureInfo.InvariantCulture));
        Line(sb, "region-day-offset " + SunMoonDayRegionDayOffset.ToString(CultureInfo.InvariantCulture));
        Line(sb, "parcel-day-length " + SunMoonDayParcelDayLength.ToString(CultureInfo.InvariantCulture));
        Line(sb, "parcel-day-offset " + SunMoonDayParcelDayOffset.ToString(CultureInfo.InvariantCulture));
        Line(sb, "zero-day-length 0");
        Line(sb, "zero-day-offset 0");
        Line(sb, "altitudes " + string.Join(' ', SunMoonDayAltitudes.Select(F)));
        Line(sb, "pin-altitudes " + string.Join(' ', region.Altitudes.Select(F)));
        Line(sb, "region-environment-is-the-scene-object true");
        Line(sb, "position-forms-without-a-land-channel " + positionForms);

        Line(sb, "section region-day-cycle");
        Line(sb, "region-day-length-interface " + iface.GetRegionDayLength().ToString(CultureInfo.InvariantCulture));
        Line(sb, "region-day-offset-interface " + iface.GetRegionDayOffset().ToString(CultureInfo.InvariantCulture));
        Line(sb, "region-day-length-field " + module.GetDayLength(region).ToString(CultureInfo.InvariantCulture));
        Line(sb, "region-day-offset-field " + module.GetDayOffset(region).ToString(CultureInfo.InvariantCulture));
        Require(
            iface.GetRegionDayLength() == SunMoonDayRegionDayLength
                && module.GetDayLength(region) == SunMoonDayRegionDayLength,
            "the region's day length did not answer the rig's word through both overloads");

        Line(sb, "section parcel-day-cycle");
        Line(sb, "parcel-day-length-field " + module.GetDayLength(parcel).ToString(CultureInfo.InvariantCulture));
        Line(sb, "parcel-day-offset-field " + module.GetDayOffset(parcel).ToString(CultureInfo.InvariantCulture));
        Require(
            module.GetDayLength(parcel) == SunMoonDayParcelDayLength
                && module.GetDayOffset(parcel) == SunMoonDayParcelDayOffset,
            "the parcel's day cycle did not answer the rig's words");
        Require(
            module.GetDayLength(parcel) != iface.GetRegionDayLength(),
            "the parcel and the region answer one day length, so the split this set exists to show is not in the file");

        Line(sb, "section directions-region");
        foreach (float altitude in SunMoonDayAltitudes)
        {
            Line(sb, "region-sun-dir " + F(altitude) + " " + SunMoonDayVec(iface.GetRegionSunDir(altitude)));
            Line(sb, "region-sun-rot " + F(altitude) + " " + SunMoonDayRot(iface.GetRegionSunRot(altitude)));
            Line(sb, "region-moon-dir " + F(altitude) + " " + SunMoonDayVec(iface.GetRegionMoonDir(altitude)));
            Line(sb, "region-moon-rot " + F(altitude) + " " + SunMoonDayRot(iface.GetRegionMoonRot(altitude)));
        }

        Line(sb, "section directions-parcel");
        foreach (float altitude in SunMoonDayAltitudes)
        {
            Line(sb, "parcel-sun-dir " + F(altitude) + " " + SunMoonDayVec(module.GetSunDir(parcel, altitude)));
            Line(sb, "parcel-sun-rot " + F(altitude) + " " + SunMoonDayRot(module.GetSunRot(parcel, altitude)));
            Line(sb, "parcel-moon-dir " + F(altitude) + " " + SunMoonDayVec(module.GetMoonDir(parcel, altitude)));
            Line(sb, "parcel-moon-rot " + F(altitude) + " " + SunMoonDayRot(module.GetMoonRot(parcel, altitude)));
        }

        Line(sb, "section zero-day-length");
        float zeroFraction = module.GetDayFractionTime(zero);
        Line(sb, "zero-day-length-fraction " + F(zeroFraction));
        Require(
            zeroFraction == 1.0f,
            $"a zero day length answered {zeroFraction}, not the clamped maximum the pin's arithmetic gives");

        // The two clock windows. Each reads the pin's own clock either side of
        // the call, so the recording carries the instant the answer was taken at
        // and the replay can compare the arithmetic there.
        Line(sb, "section day-fraction-region");
        Line(sb, SunMoonDayClock(
            () => iface.GetRegionDayFractionTime(),
            SunMoonDayRegionDayLength, SunMoonDayRegionDayOffset));
        Line(sb, "section day-fraction-parcel");
        Line(sb, SunMoonDayClock(
            () => module.GetDayFractionTime(parcel),
            SunMoonDayParcelDayLength, SunMoonDayParcelDayOffset));

        return sb.ToString();
    }

    /// <summary>
    /// What the six position forms answer on this rig. `GetEnvironment(pos)`
    /// (987-994) dereferences `m_landChannel.GetLandObject` at 989 with no null
    /// check, and that field is assigned only at 144 inside `RegionLoaded`, which
    /// the harness scene cannot satisfy.
    /// </summary>
    private static string SunMoonDayPositionForms(IEnvironmentModule iface)
    {
        try
        {
            int answered = iface.GetDayLength(new Vector3(128f, 128f, 500f));
            return "answered " + answered.ToString(CultureInfo.InvariantCulture);
        }
        catch (NullReferenceException)
        {
            return "null-land-channel";
        }
    }

    /// <summary>
    /// One `clock t &lt;before&gt; &lt;after&gt; answer &lt;value&gt;` line: the read
    /// either side of <paramref name="read"/> through the pin's own
    /// `Util.UnixTimeSinceEpochSecs` (Util.cs 1136-1140), the answer between
    /// them, and the two requirements that make the window worth recording — the
    /// answer inside it, on the tool's own reading of 1013-1018, and the two
    /// instants no more than a second apart. The window is taken in `float`, the
    /// width the answer has, for the reason Q803's copy of this helper records.
    /// </summary>
    private static string SunMoonDayClock(
        Func<float> read, int dayLength, int dayOffset)
    {
        double before = Util.UnixTimeSinceEpochSecs();
        float answer = read();
        double after = Util.UnixTimeSinceEpochSecs();

        float low = (float)SunMoonDayDayFraction(before, dayLength, dayOffset);
        float high = (float)SunMoonDayDayFraction(after, dayLength, dayOffset);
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
    /// `GetDayFractionTime`'s arithmetic (EnvironmentModule.cs 1013-1018) on the
    /// tool's side of the comparison, written out rather than called: the clamp is
    /// OpenMetaverse's `Utils.Clamp(double, double, double)` shape and NaN answers
    /// the maximum, which is what a zero day length reaches.
    /// </summary>
    private static double SunMoonDayDayFraction(double now, int dayLength, int dayOffset)
    {
        double dayfrac = dayLength;
        dayfrac = ((now + dayOffset) % dayfrac) / dayfrac;
        return dayfrac < 1 ? (dayfrac > 0 ? dayfrac : 0) : 1;
    }

    private static string SunMoonDayVec(Vector3 v)
        => F(v.X) + " " + F(v.Y) + " " + F(v.Z);

    private static string SunMoonDayRot(Quaternion q)
        => F(q.X) + " " + F(q.Y) + " " + F(q.Z) + " " + F(q.W);
}