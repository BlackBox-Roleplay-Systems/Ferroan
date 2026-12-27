// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// wind.txt: Q463's llWind and llCloud recording (P4.G7.11, wind, cloud and the
// agent environment), two sections on two wind states and one script:
//
// - volumes: the pin's own WindModule registered on the scene and answering,
//   [Weather] on and one sphere wind volume in its store, and the host prim at
//   (100.6, 100.4, 50.0) — a position with fractional parts on both horizontal
//   axes, so the integer sample point the pin casts to is 0.6 metres west and
//   0.4 metres south of the true one. The volume is centred at (106.0, 100.0, 50.0)
//   with radius 12, falloff start 0.25 (full strength to 3 m, then a smoothstep
//   to nothing at the radius) and velocity <3, -1.5, 2.25>, all three components
//   non-zero. The five llWind cases walk the falloff band from inside it out and
//   past the edge: the zero offset casts to 6 m from the centre and answers
//   20/27 of the velocity, <6,0,0> casts onto the centre and answers all of it,
//   <10,0,0> casts to 4 m and answers 704/729 of it, <-6,0,0> casts exactly onto
//   the radius and answers nothing, and <-500,500,0> leaves the region and
//   answers nothing. The vertical component is in every non-zero answer's input
//   and in none of its outputs, which is the pin's `wind.Z = 0f` at
//   LSLSystemAPI.cs 10153. The three llCloud cases are the same offsets and the
//   same constant.
// - no-wind-section: the same prim and the same script on a region ini with no
//   [Wind] section at all, so the module is constructed, reads no gate and never
//   takes the region (WindModule.cs 106-109) and RequestModuleInterface never
//   finds it. This file requires that lookup to be null before it runs, so
//   llWind answers through the pin's `windMod == null` arm at 10147-10148 and
//   every case is the zero vector and +0 for the cloud.
//
// **No wind model plugin is in either section, and that is forced.** The row's
// oracle clause asks for the wind "on a fixed seed", but the pin's default model,
// SimpleRandomWind, refills its 16x16 matrix from `Random.Shared` on every tick
// (SimpleRandomWind.cs 85 and 95-96, reached through `GenWind` at
// WindModule.cs 691-700), which is
// a global source no caller can seed, and `IWindModule` exposes no route to the
// plugin or to that matrix — its whole surface is WindSpeed, WindSpeedAt,
// WindSet, WindParamSet, WindParamGet, WindActiveModelPluginName and WindVolumes
// (IWindModule.cs 43-101), and WindSet reaches only ZephyrWind's override, which
// is a terrain-and-sun model this tree does not port. The other two discovered
// models are no better: ConfigurableWind's wind comes from `DateTime.Now` and is
// uniform over the region. So a fixed matrix cannot be recorded at the pin
// through its own API, and crates/ferroan-scene/src/wind.rs records the same
// finding from the other side — "no wind value can be compared across the two"
// from SimpleRandomWind, whose port keeps "the range and the uniformity" and
// whose packet test encodes a fixed matrix. What the two sections fix instead is
// the module's other deterministic input, the weather volumes, with the pin
// taking its own "Defaulting to no wind" arm (WindModule.cs 153-158) for the
// model: `wind_plugin` names a plugin discovery cannot find, so the module is
// registered and answering and its model contributes nothing. The 16x16 cell
// lookup, its clamp and the saturating (int) cast are not this recording's to
// witness; Q570's wind tests pin them at crates/ferroan-scene/src/wind_oracle_tests.rs.
//
// The answers are the script's own exact F and V text (the pin's float spelling:
// sign, 24-bit significand, power of two, the zero's sign read with llAtan2),
// one llSay line per case on channel 0. wind.lsl is the script and
// wind-cases.txt the name and expression of every case. The Rust compare in
// crates/ferroan-scene/src/frame/tests/wind_replay.rs replays both sections on
// the Ferroan frame through the region-start path, over the same host position,
// the same volume spec and the same two ini states, and tests beside it the
// rules a recording cannot carry: the gone part, which answers the pin's null
// host zero and not a refusal, and the constant llCloud answers when nothing
// is registered at all.
//
// The pin's own tests of these names are LSL_ApiWindTests (the rig: a
// WindModule through SetupSceneModules, a volume through WindVolumes.Create, and
// three assertions that the vertical part never reaches a script) and
// LSL_ApiCloudTests for the constant. A NaN offset is no case here either, for
// the reason Q457's ground recording gives: the pin's (int) cast of a NaN is 0
// and no answer exists that two implementations must agree on beyond that.

using OpenSim.Region.CoreModules.World.Wind;
using OpenSim.Region.Framework.Interfaces;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class WindSet : RecordingSet
    {
        public override string Name => "wind";

        public override string Record(string revision, bool yengine) => RunWind(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("wind.lsl", WindScript), ("wind-cases.txt", CasesText(WindCases)) };
    }

    // ── The wind cases (Q463, the G7.11 row) ──────────────────────────────────

    private static readonly (string Name, string Expr)[] WindCases =
    {
        // llWind: the zero offset, whose sample point is 6 m west of the volume's
        // centre and so answers the smoothstep partway; the offset that lands the
        // sample exactly on the centre and answers all of the velocity; the one
        // that lands 4 m out and answers most of it; the one that lands exactly
        // on the radius, where the pin's Falloff returns 0 and the volume is
        // skipped — and whose sign is therefore part of the answer; and the
        // offset that leaves the region, which the row names.
        ("wind_center", "V(llWind(<0.0,0.0,0.0>))"),
        ("wind_on_centre", "V(llWind(<6.0,0.0,0.0>))"),
        ("wind_in_falloff", "V(llWind(<10.0,0.0,0.0>))"),
        ("wind_on_radius", "V(llWind(<-6.0,0.0,0.0>))"),
        ("wind_off_region", "V(llWind(<-500.0,500.0,0.0>))"),
        // llCloud at three of the same offsets: the pin's body is `return 0f;`
        // (10137-10141) and reads neither the offset, the world nor the host, so
        // every answer is +0 and a handler that consulted anything would not be.
        ("cloud_center", "F(llCloud(<0.0,0.0,0.0>))"),
        ("cloud_on_centre", "F(llCloud(<6.0,0.0,0.0>))"),
        ("cloud_off_region", "F(llCloud(<-500.0,500.0,0.0>))"),
    };

    /// <summary>The script both sections rezz: the exact-text renderer, then one
    /// llSay line per case in list order.</summary>
    private static string WindScript => ExactScript(WindCases);

    // The rig, in one place because the Rust replay builds the same one. The
    // host stands 5.4 m west and 0.4 m north of the volume's centre in the true
    // position and exactly 6 m west in the integer one the pin casts to, which is
    // what puts the zero-offset case in the falloff band and separates the
    // integer sample from the true one.
    private static readonly Vector3 WindHostAt = new(100.6f, 100.4f, 50.0f);

    private static readonly Vector3 WindVolumeCenter = new(106.0f, 100.0f, 50.0f);

    private const float WindVolumeRadius = 12.0f;

    /// <summary>Full strength to a quarter of the radius, then a smoothstep.</summary>
    private const float WindVolumeFalloff = 0.25f;

    /// <summary>Ten minutes: the run is seconds long and the store's clock only
    /// moves forward, so no case can expire between the creation and the read.</summary>
    private const float WindVolumeLifetime = 600.0f;

    /// <summary>All three components non-zero, so the vertical part's drop at
    /// 10153 is visible in every non-zero answer.</summary>
    private static readonly Vector3 WindVolumeVelocity = new(3.0f, -1.5f, 2.25f);

    // ── The run ───────────────────────────────────────────────────────────────

    /// <summary>
    /// The two sections, one harness each: the module registered and answering
    /// with one volume in its store, and the module constructed but never taking
    /// the region. Both run the same script, so the sections' answers tell the
    /// two wind states apart by name.
    /// </summary>
    private static string RunWind(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        string script = WindScript;
        string scriptHash = Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script)));

        // ── volumes: the module answering, one sphere in its store ──
        using (var h = WindHarness(yengine, windSection: true))
        {
            IWindModule wind = RequireWind(h, "the scene carries no wind module");
            var part = WindPrim(h, WindHostAt);
            int handle = wind.WindVolumes.Create(
                Source,
                Owner,
                new WindVolumeSpec
                {
                    Shape = WindVolumeShape.Sphere,
                    Center = WindVolumeCenter,
                    Radius = WindVolumeRadius,
                    Height = 0.0f,
                    FalloffStart = WindVolumeFalloff,
                    LifetimeSeconds = WindVolumeLifetime,
                    Velocity = WindVolumeVelocity,
                });
            Require(handle > 0, "the recording's wind volume was refused with handle " + handle);
            var run = RunWindSection(h, part);
            Line(sb, "section volumes");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + scriptHash);
            WriteWindSaid(sb, run.Said);
            Line(sb, "queue " + run.Queue);
        }

        // ── no-wind-section: the module constructed, the region never taken ──
        using (var h = WindHarness(yengine, windSection: false))
        {
            Require(
                h.Scene.RequestModuleInterface<IWindModule>() == null,
                "a region ini with no [Wind] section registered the wind module");
            var part = WindPrim(h, WindHostAt);
            var run = RunWindSection(h, part);
            Line(sb, "section no-wind-section");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + scriptHash);
            WriteWindSaid(sb, run.Said);
            Line(sb, "queue " + run.Queue);
        }

        return sb.ToString();
    }

    /// <summary>
    /// A harness for one wind section: the chat throttle's config the said runs
    /// use, the ChatModule that records every llSay, the pin's own WindModule
    /// through the same SetupSceneModules pass every other module rides, and —
    /// for the first section only — the [Wind] gate on with a plugin name no
    /// discovery finds, so the module is registered and its model contributes
    /// nothing. The [Weather] section is on in both, so the volume store exists
    /// in both and the second section's zeros are the module's absence and not
    /// the store's.
    /// </summary>
    private static SchedulerHarness WindHarness(bool yengine, bool windSection)
    {
        var h = new SchedulerHarness(
            cfg =>
            {
                cfg.AddConfig("Chat");
                if (windSection)
                {
                    var wind = cfg.AddConfig("Wind");
                    wind.Set("enabled", "true");
                    // A name PluginDiscoveryFactory cannot return an extension
                    // node for, so WindModule.cs 139-158 leaves
                    // m_activeWindPlugin null and logs its "Defaulting to no
                    // wind": the module answers, and the model adds nothing.
                    wind.Set("wind_plugin", "FerroanRecordingHasNoWindModel");
                }
                cfg.AddConfig("Weather").Set("enabled", "true");
            },
            withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule(), new WindModule());
        return h;
    }

    /// <summary>The scene's wind module, required to be there.</summary>
    private static IWindModule RequireWind(SchedulerHarness h, string problem)
    {
        IWindModule wind = h.Scene.RequestModuleInterface<IWindModule>();
        Require(wind != null, problem);
        return wind;
    }

    /// <summary>A prim at <paramref name="at"/>, placed the way the ground and
    /// the scale sections place theirs.</summary>
    private static SceneObjectPart WindPrim(SchedulerHarness h, Vector3 at)
    {
        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = Source,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = at;
        return part;
    }

    /// <summary>
    /// One section's run: rez the wind script into <paramref name="part"/>, pump
    /// until it said every case and waits, and record the lines and the queue.
    /// The run fails loudly unless the script settled on every case.
    /// </summary>
    private static (List<(int Channel, string Message)> Said, int Queue) RunWindSection(
        SchedulerHarness h, SceneObjectPart part)
    {
        UUID item = h.RezScriptInto(part, WindScript);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.SaidOn.Count >= WindCases.Length && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the wind script did not say every case: " + h.Diagnose(item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the wind script is " + h.RunStateOf(item));
        if (h.SaidOn.Count != WindCases.Length)
            throw new InvalidOperationException($"the wind run said {h.SaidOn.Count} lines, not {WindCases.Length}");
        return (h.SaidOn.ToList(), tap.Queue().Count);
    }

    /// <summary>One section's said lines, every one on channel 0, as hex.</summary>
    private static void WriteWindSaid(StringBuilder sb, List<(int Channel, string Message)> said)
    {
        foreach (var (channel, message) in said)
        {
            if (channel != 0)
                throw new InvalidOperationException("the wind script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
    }
}