// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q169 (P3.23c): the balloon recording. It runs the harness's own `balloon`
// scenario (Harness.cs 1004-1016: VEHICLE_TYPE_BALLOON with its presets, hover
// 5 m, from rest on level ground, no motor, 40 s) at physics rate 0 - one
// physics step per 1/11 s heartbeat, six solver collision steps inside each -
// on the deterministic linux-x64 joltc the pin records (origin Rebuilt, joltc
// 886e0886, Jolt e77f1755), with the shipped [Jolt] section (VehicleBehaviour
// = InWorldz at RegionServerDefaults.ini 1503 and the effective presets the
// InWorldz legacy set, JoltConfig.cs 305-308) and the injected VehicleClock
// (ClockEpoch 2000-01-01T00:00:00Z, Harness.cs 1872; only differences reach the
// controller).
//
// This is the integrated channel the row's lift and settling close on, under a
// known gravity: the shipped section's own `Gravity = -9.80665`
// (RegionServerDefaults.ini 1411), which the scene carries as
// `JoltScene.DefaultGravity` (159, set at 498 from the backend settings) and
// which the recording reads off the live scene rather than transcribing. The
// hover mode is the stock one - InWorldz, whose balloon gets Halcyon's hover
// law and ReactToWind (VehicleController.cs 3656-3657) - and `VehiclePresetDriveTests.SecondLife()`
// (line 47) is the secondary case this recording does not make, as in Q161's
// boat and Q167's airplane: `BalloonWatch.Confirm` refuses to record any run
// whose behaviour or preset set is not the stock mode the row requires.
//
// The row's "exact commands" are the run's own effective vehicle parameters,
// read off the live controller the scenario's type call left behind
// (`BalloonWatch.Read`), the same set Q164's attract recordings carry: every
// documented float and vector param and the engine's flag word, as the
// controller holds them when the run starts. The replay issues the scenario's
// own commands and holds its own controller to those words bit for bit; the
// crate's preset table is the producer of them, never the reference.
//
// The row's "positional window" is the sample trace: one line per heartbeat
// with the pose, both velocities and the rotation, plus the `lift` line's
// figures measured off the pin's own samples - the target height, the pin's
// own hover butter zone, the peak and the end, the offset each leaves from the
// target, the first sample that reaches the zone and the first from which the
// run stays inside it, the last five seconds' worst offset, range and vertical
// speed, and the overshoot as a share of the lift. Those figures are what tell
// a lift from a sink and a settle from a drift; a recording of the samples
// alone would not say which of them the run did.
//
// The butter zone is read out of the pin, not written down here:
// `HalcyonVehicleLaws.AtHoverHeightTolerance` (517) is a private const and is
// read by reflection, times the run's own effective hover efficiency, so the
// recorded `butter` word is the pin's law's own dead band and not a number
// this file transcribes. The row's 0.02 m is `VehicleHoverTests.cs` 64's bound
// on the Second Life spring; what the stock preset's integrated run under this
// mode reaches is measured here and reported, not assumed.
//
// As for boat.txt, carturn.txt and attract-*.txt, the mode words and the box
// are read off the run itself, not transcribed: `BalloonWatch.Read` takes them
// from the scene `Harness.Run` built and the actor its `Setup` placed while
// both are still live, and `BalloonWatch.Confirm` refuses to record when any
// of them is not the stock mode the row requires or not a word the shipped
// section sets for itself.
//
// Two reads must match. The pinned checkout is not modified.

using System.Globalization;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Region.PhysicsModules.Jolt;
using OpenSim.Region.PhysicsModules.Jolt.Harness;
using OpenSim.Region.PhysicsModules.Jolt.Vehicles;
using OpenSim.Region.PhysicsModules.SharedBase;
// The enum `Harness.MakeVehicle` takes (Harness.cs 639, and the scenario's call
// at 1012). `OpenSim.Region.PhysicsModules.Jolt.Vehicles` declares a second,
// equal `Vehicle`, and this is the one the harness's own scenario names.
using HarnessVehicle = OpenSim.Region.PhysicsModules.SharedBase.Vehicle;

namespace Ferroan.JoltConfigOracle;

static partial class RecordOracle
{
    /// <summary>Q169's balloon channel: the harness `balloon` scenario, read twice.</summary>
    internal static string BalloonText()
    {
        string first = CaptureBalloon();
        string second = CaptureBalloon();
        if (!string.Equals(first, second, StringComparison.Ordinal))
            throw new InvalidOperationException("balloon recording differed between two reads");
        return first;
    }

    // The documented parameter lists are the attract recorder's (Q164): the same
    // declaration order, the same six stubbed InWorldz members left out. Read
    // through here rather than retyped so the two recordings cannot drift apart
    // over one enum, and so this channel names them for itself. Properties, not
    // fields: a static field initialiser in one part of a partial class has no
    // declared order against another part's, and a copy taken before the
    // declaration it copies would be null.
    static (string Name, VehFloatParam Key)[] BalloonFloats => AttractFloats;
    static (string Name, VehVectorParam Key)[] BalloonVecs => AttractVecs;

    /// <summary>The tail window the settle figures measure over. A measurement
    /// of the pin's own run, not an acceptance criterion: the row's envelope is
    /// the replay's.</summary>
    const double BalloonTailSeconds = 5.0;

    static string CaptureBalloon()
    {
        NativeIdentity native = RequireAnchor();
        Scenario source = Harness.Find("balloon");
        if (source == null)
            throw new InvalidOperationException("the harness has no balloon scenario");
        // `ShippedConfig` is the harness's own default (Harness.cs 122) and this
        // recording's claim, so it is set here rather than left to the default:
        // the run starts from the [Jolt] section of RegionServerDefaults.ini,
        // which 1857-1859 copies into the config the scene loads.
        var options = new HarnessOptions { PhysicsRateHz = 0, ShippedConfig = true };
        // The run's own words. `Harness.Run` hands back only the result and
        // disposes the scene with it, so the read hangs off the scenario's own
        // `Setup`: the pin's Setup places the box, makes it the vehicle type and
        // applies the (empty) override list, and this reads the scene, the actor
        // and the controller's effective parameters while all three are still
        // live. `Find` returns the harness list's own scenario, so its delegate
        // goes back in the `finally` and the list is left as found - for the
        // second read below and for every other channel this oracle writes.
        var watch = new BalloonWatch();
        Action<Run> scenarioSetup = source.Setup;
        RunResult result;
        try
        {
            source.Setup = run =>
            {
                scenarioSetup(run);
                watch.Read(run);
            };
            result = Harness.Run(source, options);
        }
        finally
        {
            source.Setup = scenarioSetup;
        }
        ConfirmLoaded(native);
        IConfig shipped = Harness.ShippedJolt();
        watch.Confirm(shipped);

        // The run's own constants: Harness.Run takes Duration and Hold from the
        // options or the scenario's delegates (Harness.cs 1847-1848). The
        // balloon scenario sets no hold of its own, so it takes the harness's
        // default (Scenario.DefaultHold, 757) and never releases a motor: there
        // is no motor to release and no stop rule (the scenario sets no
        // StopAtRest), so the run carries every heartbeat of its 40 s.
        double dt = 1.0 / options.RateHz;
        double duration = options.Duration ?? source.DefaultDuration(0f);
        double hold = options.Hold ?? source.DefaultHold(0f);
        double releaseAt = watch.ReleaseAt;
        (float[] heights, float water) = source.World(0f);
        var text = new StringBuilder();
        text.Append(FormatLine).Append('\n');
        text.Append("channel harness\n");
        text.Append("scenario balloon\n");
        text.Append("baseline ").Append(Baseline).Append('\n');
        text.Append("source VehicleController.cs 1018-1037\n");
        text.Append("source VehicleController.cs 1062-1088\n");
        text.Append("source VehicleController.cs 1132-1175\n");
        text.Append("source VehicleController.cs 1175-1249\n");
        text.Append("source VehicleController.cs 1754-1813\n");
        text.Append("source VehicleController.cs 2122-2383\n");
        text.Append("source VehicleController.cs 2198-2216\n");
        text.Append("source VehicleController.cs 2271-2272\n");
        text.Append("source VehicleController.cs 2327-2381\n");
        text.Append("source VehicleController.cs 3648-3658\n");
        text.Append("source VehicleController.cs 4061-4096\n");
        text.Append("source HalcyonVehicleLaws.cs 512-566\n");
        text.Append("source VehicleProperties.cs 83-104\n");
        text.Append("source VehicleProperties.cs 111-125\n");
        text.Append("source VehicleDynamicsState.cs 82-117\n");
        text.Append("source JoltScene.cs 159\n");
        text.Append("source JoltScene.cs 498\n");
        text.Append("source JoltConfig.cs 305-308\n");
        text.Append("source JoltConfig.cs 409-412\n");
        text.Append("source RegionServerDefaults.ini 1411\n");
        text.Append("source RegionServerDefaults.ini 1503\n");
        text.Append("source Harness.cs 385-389\n");
        text.Append("source Harness.cs 598-603\n");
        text.Append("source Harness.cs 639-645\n");
        text.Append("source Harness.cs 736-745\n");
        text.Append("source Harness.cs 1004-1016\n");
        text.Append("source Harness.cs 1840-1950\n");
        text.Append("source Harness.cs 2007-2018\n");
        text.Append("native_file ").Append(native.File).Append('\n');
        text.Append("native_size ").Append(native.Bytes.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("native_sha256 ").Append(native.Sha256).Append('\n');
        text.Append("native_rid ").Append(native.Rid).Append('\n');
        text.Append("native_origin ").Append(native.Origin).Append('\n');

        // The vehicle choice the run's own scene and actor carried, confirmed
        // against the section the harness loaded into that scene.
        text.Append("behaviour ").Append(watch.Behaviour).Append('\n');
        text.Append("presets ").Append(watch.Presets).Append('\n');
        text.Append("vehicle_type ").Append(watch.VehicleType.ToString(CultureInfo.InvariantCulture)).Append('\n');

        // The known gravity: the scene's own, read off it, beside the section
        // key that set it.
        text.Append("gravity ").Append(F(watch.GravityX)).Append(' ').Append(F(watch.GravityY))
            .Append(' ').Append(F(watch.GravityZ)).Append('\n');
        text.Append("gravity_ini ").Append(watch.GravityIni).Append('\n');

        // The run's inputs, as the harness ran them.
        text.Append("rate_hz ").Append(options.RateHz.ToString("0.###", CultureInfo.InvariantCulture)).Append('\n');
        text.Append("physics_rate_hz ").Append(options.PhysicsRateHz.ToString("0.###", CultureInfo.InvariantCulture)).Append('\n');
        text.Append("collision_steps ").Append(watch.CollisionSteps.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("heartbeat ").Append(F((float)dt)).Append('\n');
        text.Append("duration ").Append(F((float)duration)).Append('\n');
        text.Append("hold ").Append(F((float)hold)).Append('\n');
        text.Append("key_repeat ").Append(F(options.KeyRepeat)).Append('\n');
        text.Append("release_at ").Append(F((float)releaseAt)).Append('\n');
        text.Append("warm_up ").Append(options.WarmUpStep ? "1" : "0").Append('\n');
        text.Append("stop_at_rest ").Append(watch.StopAtRest ? "1" : "0").Append('\n');
        text.Append("water ").Append(F(water)).Append('\n');
        text.Append("terrain_level ").Append(F(heights[0])).Append('\n');
        text.Append("terrain_rows ").Append(heights.Length.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("terrain_sha256 ").Append(HashBytes(RawBytes(heights))).Append('\n');

        // The box as Setup placed it, read off the actor the run built. The
        // scenario's own call is `AddBoxOnGround((1,1,1), 128, 128, Identity)`
        // (Harness.cs 1011), which is `AddBox` at `GroundAt(128,128) + size.Z/2
        // + lift + 0.02` (598-603) - 25.52 m on the course's flat 25 m ground -
        // and `AsSimulatorAdds` then sets the simulator-default wood material
        // (friction 0.6, restitution 0.5, gravity modifier 1, buoyancy 0,
        // Harness.cs 478-491) with AddBox's density 1000. The vehicle's own
        // buoyancy comes from the type's presets, which is why the actor's word
        // below is the preset's and not the material's.
        text.Append("box_size ").Append(F(watch.Size.X)).Append(' ').Append(F(watch.Size.Y)).Append(' ').Append(F(watch.Size.Z)).Append('\n');
        text.Append("box_position ").Append(F(watch.Position.X)).Append(' ').Append(F(watch.Position.Y)).Append(' ').Append(F(watch.Position.Z)).Append('\n');
        text.Append("box_rotation ").Append(F(watch.Rotation.X)).Append(' ').Append(F(watch.Rotation.Y)).Append(' ')
            .Append(F(watch.Rotation.Z)).Append(' ').Append(F(watch.Rotation.W)).Append('\n');
        text.Append("box_density ").Append(F(watch.Density)).Append('\n');
        text.Append("box_friction ").Append(F(watch.Friction)).Append('\n');
        text.Append("box_restitution ").Append(F(watch.Restitution)).Append('\n');
        text.Append("box_gravity_modifier ").Append(F(watch.GravityModifier)).Append('\n');
        text.Append("box_buoyancy ").Append(F(watch.Buoyancy)).Append('\n');

        // The exact corrective commands: the effective parameter set the
        // controller holds when the run starts - the type's presets under the
        // InWorldz behaviour, the scenario's own vector call and the (empty)
        // override list - as the controller itself answers. The replay issues
        // the same commands and holds its own controller to these words.
        text.Append("vehicle_floats ");
        text.Append(string.Join(' ', BalloonFloats.Select(pair =>
            pair.Name + "=" + F(watch.Float(pair.Key)))));
        text.Append('\n');
        text.Append("vehicle_vecs ");
        text.Append(string.Join(' ', BalloonVecs.Select(pair =>
        {
            Vector3 v = watch.Vector(pair.Key);
            return pair.Name + "=" + F(v.X) + "-" + F(v.Y) + "-" + F(v.Z);
        })));
        text.Append('\n');
        text.Append("vehicle_flags ").Append(watch.Flags.ToString("X8", CultureInfo.InvariantCulture)).Append('\n');

        int frames = (int)Math.Ceiling(duration / dt - 1e-9);
        // The scenario has no stop rule of its own and the box never leaves the
        // region, so the run carries every heartbeat of its 40 s; a run that
        // stopped early would not be the row's window and is refused here
        // rather than recorded.
        if (result.Samples.Count != frames)
            throw new InvalidOperationException(
                "balloon ran " + result.Samples.Count.ToString(CultureInfo.InvariantCulture)
                + " samples, not the scenario's " + frames.ToString(CultureInfo.InvariantCulture) + " heartbeats");
        if (result.Samples.Count == 0)
            throw new InvalidOperationException("the balloon run carried no samples");
        text.Append("sample_count ").Append(result.Samples.Count.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("frames ").Append(frames.ToString(CultureInfo.InvariantCulture)).Append('\n');
        AppendSummary(text, result.Summary);
        text.Append(BalloonLiftLine(result, watch, heights[0], duration));

        foreach ((int index, Sample sample) in result.Samples.Index())
        {
            text.Append("i=").Append(index.ToString(CultureInfo.InvariantCulture));
            text.Append(" t=").Append(D(sample.T));
            text.Append(" px=").Append(F(sample.Position.X));
            text.Append(" py=").Append(F(sample.Position.Y));
            text.Append(" pz=").Append(F(sample.Position.Z));
            text.Append(" vx=").Append(F(sample.Velocity.X));
            text.Append(" vy=").Append(F(sample.Velocity.Y));
            text.Append(" vz=").Append(F(sample.Velocity.Z));
            text.Append(" wx=").Append(F(sample.AngularVelocity.X));
            text.Append(" wy=").Append(F(sample.AngularVelocity.Y));
            text.Append(" wz=").Append(F(sample.AngularVelocity.Z));
            text.Append(" qx=").Append(F(sample.Rotation.X));
            text.Append(" qy=").Append(F(sample.Rotation.Y));
            text.Append(" qz=").Append(F(sample.Rotation.Z));
            text.Append(" qw=").Append(F(sample.Rotation.W));
            text.Append(" tilt=").Append(F(sample.Tilt));
            text.Append(" touching=").Append(sample.Touching ? "1" : "0");
            text.Append(" awake_bodies=").Append(sample.Active.ToString(CultureInfo.InvariantCulture));
            text.Append(" height=").Append(F(sample.Height));
            text.Append('\n');
        }
        return text.ToString().Replace("\r\n", "\n");
    }

    /// <summary>The lift and settle figures, every one of them measured off the
    /// pin's own samples and the pin's own effective parameters.
    /// `target_z` is the course's ground under the run's own effective hover
    /// height, `butter` the hover law's dead band, and the two `*_t` figures the
    /// first sample that reaches the band and the first from which the run stays
    /// inside it; both are NaN when the run never gets there.</summary>
    static string BalloonLiftLine(RunResult result, BalloonWatch watch, float terrain, double duration)
    {
        List<Sample> samples = result.Samples;
        float hoverHeight = watch.Float(VehFloatParam.HoverHeight);
        float efficiency = watch.Float(VehFloatParam.HoverEfficiency);
        float target = terrain + hoverHeight;
        float butter = BalloonButterTolerance() * efficiency;
        float start = watch.Position.Z;
        double tailFrom = duration - BalloonTailSeconds;
        float peak = float.NaN;
        double peakT = double.NaN;
        double reachT = double.NaN;
        int lastOutside = -1;
        float tailOffset = 0f;
        float tailLow = float.MaxValue;
        float tailHigh = float.MinValue;
        float tailSpeed = 0f;
        for (int i = 0; i < samples.Count; i++)
        {
            Sample s = samples[i];
            float z = s.Position.Z;
            if (float.IsNaN(peak) || z > peak)
            {
                peak = z;
                peakT = s.T;
            }
            float offset = MathF.Abs(z - target);
            if (double.IsNaN(reachT) && offset <= butter)
                reachT = s.T;
            if (offset > butter)
                lastOutside = i;
            if (s.T > tailFrom)
            {
                tailOffset = MathF.Max(tailOffset, offset);
                tailLow = MathF.Min(tailLow, z);
                tailHigh = MathF.Max(tailHigh, z);
                tailSpeed = MathF.Max(tailSpeed, MathF.Abs(s.Velocity.Z));
            }
        }
        // The run stays inside the band from the sample after the last one that
        // is outside it, and only if that sample is the last of the run: a band
        // entered and left again is not a settle.
        double holdT = double.NaN;
        if (lastOutside >= 0 && lastOutside + 1 < samples.Count)
            holdT = samples[lastOutside + 1].T;
        Sample last = samples[^1];
        float lift = target - start;
        var text = new StringBuilder();
        text.Append("lift");
        text.Append(" start_z=").Append(F(start));
        text.Append(" target_z=").Append(F(target));
        text.Append(" hover_height=").Append(F(hoverHeight));
        text.Append(" hover_efficiency=").Append(F(efficiency));
        text.Append(" butter=").Append(F(butter));
        text.Append(" peak_z=").Append(F(peak));
        text.Append(" peak_t=").Append(R(peakT));
        text.Append(" reach_t=").Append(R(reachT));
        text.Append(" hold_t=").Append(R(holdT));
        text.Append(" end_z=").Append(F(last.Position.Z));
        text.Append(" offset_end=").Append(F(MathF.Abs(last.Position.Z - target)));
        text.Append(" offset_peak=").Append(F(peak - target));
        text.Append(" overshoot=").Append(F(lift == 0f ? 0f : (peak - target) / lift));
        text.Append(" tail_max_offset=").Append(F(tailOffset));
        text.Append(" tail_z_range=").Append(F(tailHigh - tailLow));
        text.Append(" tail_max_vertical_speed=").Append(F(tailSpeed));
        text.Append(" touching_at_end=").Append(last.Touching ? "1" : "0");
        text.Append('\n');
        return text.ToString();
    }

    /// <summary>A double figure the way the other recordings write one: the
    /// round-trip form, so NaN stays the word the replay parses.</summary>
    static string R(double value) => value.ToString("R", CultureInfo.InvariantCulture);

    /// <summary>The hover law's own dead-band tolerance, read out of the pin:
    /// `HalcyonVehicleLaws.AtHoverHeightTolerance` (517) is a private const, so
    /// reflection is the only reader. The recorded band is that constant times
    /// the run's effective hover efficiency, which is what
    /// `HoverVelocityChange` (538) compares against.</summary>
    static float BalloonButterTolerance()
    {
        const BindingFlags flags = BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic;
        FieldInfo field = typeof(HalcyonVehicleLaws).GetField("AtHoverHeightTolerance", flags)
            ?? throw new InvalidOperationException("HalcyonVehicleLaws.AtHoverHeightTolerance is missing");
        if (!field.IsLiteral || field.FieldType != typeof(float))
            throw new InvalidOperationException("AtHoverHeightTolerance is not a float constant");
        return (float)field.GetRawConstantValue();
    }

    /// <summary>The balloon run's own words, read off the scene, the actor and
    /// the controller the scenario's `Setup` left, and the checks that tie them
    /// to the shipped [Jolt] section the harness loaded into that scene, to the
    /// scenario's own run, and to the mode the row requires.</summary>
    sealed class BalloonWatch
    {
        public string Behaviour;
        public string Presets;
        public int VehicleType;
        public int CollisionSteps;
        public Vector3 Size;
        public Vector3 Position;
        public Quaternion Rotation;
        public float Density;
        public float Friction;
        public float Restitution;
        public float GravityModifier;
        public float Buoyancy;
        public double ReleaseAt;
        public bool StopAtRest;
        public float GravityX;
        public float GravityY;
        public float GravityZ;
        public string GravityIni;

        /// <summary>The effective parameter set, as the controller answers it.</summary>
        public readonly Dictionary<VehFloatParam, float> FloatValues = new();
        public readonly Dictionary<VehVectorParam, Vector3> VecValues = new();
        public int Flags;

        public float Float(VehFloatParam key) => FloatValues[key];
        public Vector3 Vector(VehVectorParam key) => VecValues[key];

        /// <summary>Reads the run while it is live. `JoltScene.VehicleSettings`
        /// is what `JoltConfig.ToVehicleSettings` (JoltConfig.cs 330-333) handed
        /// the controllers when the loaded section built it (JoltScene.cs 97 and
        /// 406), `CollisionSteps` the solver's count for the step rate the scene
        /// runs at (JoltScene.cs 158 and 473, from `CollisionStepsAt`,
        /// JoltConfig.cs 409-412), `DefaultGravity` the world gravity the
        /// backend was built with (159, set at 498) and which the vehicle
        /// controller applies itself, and the type code the one `MakeVehicle`
        /// put on the actor (Harness.cs 639-645, through SceneObjectPart's
        /// `PhysActor.VehicleType = type`). The scene words are internal to the
        /// module and the controller field is private to the actor, so all four
        /// are read by reflection, as the other harness recordings read the
        /// scene's own settings.</summary>
        public void Read(Run run)
        {
            if (run.PhysicsScene is not JoltScene scene)
                throw new InvalidOperationException("the balloon run's scene was not Jolt");
            object settings = Member(scene, "VehicleSettings");
            Behaviour = ((VehicleBehaviour)Member(settings, "Behaviour")).ToString();
            Presets = ((VehiclePresetSet)Member(settings, "Presets")).ToString();
            CollisionSteps = (int)Member(scene, "CollisionSteps");
            object gravity = Member(scene, "DefaultGravity");
            GravityX = Component(gravity, "X");
            GravityY = Component(gravity, "Y");
            GravityZ = Component(gravity, "Z");
            PhysicsActor actor = run.Actor;
            if (actor == null)
                throw new InvalidOperationException("the balloon scenario placed no actor");
            VehicleType = actor.VehicleType;
            Size = run.ActorSize;
            Position = actor.Position;
            Rotation = actor.Orientation;
            Density = actor.Density;
            Friction = actor.Friction;
            Restitution = actor.Restitution;
            GravityModifier = actor.GravModifier;
            Buoyancy = actor.Buoyancy;
            ReleaseAt = run.ReleaseAt;
            StopAtRest = run.StopAtRest;
            VehicleController controller = (VehicleController)Member(actor, "_vehicle");
            if (controller == null)
                throw new InvalidOperationException("the actor carries no vehicle controller");
            foreach ((string name, VehFloatParam key) in BalloonFloats)
                FloatValues[key] = controller.GetFloatParam(key);
            foreach ((string name, VehVectorParam key) in BalloonVecs)
                VecValues[key] = controller.GetVecParam(key);
            object props = Member(controller, "_props");
            Flags = (int)(ExtendedVehicleFlags)Member(props, "Flags");
        }

        /// <summary>Refuses to record when the run's words are not the stock
        /// mode the row requires, not what the shipped section sets for itself,
        /// or not the run the scenario describes. Every expectation below is the
        /// pin's own enum member, const or the section's own key, never a
        /// transcribed word.</summary>
        public void Confirm(IConfig shipped)
        {
            // The mode the row requires: the stock InWorldz behaviour and, under
            // it with `VehiclePresets` unset, the legacy preset values
            // (JoltConfig.cs 305-308). `VehiclePresetDriveTests.SecondLife()` is
            // the row's secondary case and is not recorded here.
            Require(Behaviour, VehicleBehaviour.InWorldz.ToString(), "the run's vehicle behaviour");
            Require(Presets, VehiclePresetSet.Legacy.ToString(), "the run's effective presets");
            // The type code is the enum member the scenario's own `MakeVehicle`
            // call names (Harness.cs 1012).
            int balloon = (int)HarnessVehicle.TYPE_BALLOON;
            if (VehicleType != balloon)
                throw new InvalidOperationException(
                    "the actor carries vehicle type " + VehicleType.ToString(CultureInfo.InvariantCulture)
                    + "; the scenario makes " + HarnessVehicle.TYPE_BALLOON);
            // The section's own spellings, where it sets one: `VehiclePresets`
            // overrides the behaviour's set where the section sets it
            // (JoltConfig.cs 306), so a section that set it to Documented has to
            // be seen here rather than read off the run's word alone.
            Same(shipped, "VehicleBehaviour", Behaviour);
            Same(shipped, "VehiclePresets", Presets);
            // The solver's steps at the rate the run took. `PhysicsStepRate` is
            // 0, so `CollisionStepsAt(0)` is the section's own `CollisionSteps`
            // (JoltConfig.cs 409-412) and the scene solves with it (473).
            string steps = shipped.Get("CollisionSteps");
            if (steps == null
                || !int.TryParse(steps.Trim(), NumberStyles.Integer, CultureInfo.InvariantCulture, out int want)
                || want != CollisionSteps)
            {
                throw new InvalidOperationException(
                    "the shipped [Jolt] section sets CollisionSteps " + (steps ?? "nothing")
                    + " and the run solved with " + CollisionSteps.ToString(CultureInfo.InvariantCulture));
            }
            // The row's known gravity: the section's own `Gravity` key, parsed
            // the way the module parses it, and the scene's own copy of it. A
            // scene that ran under another gravity is not this row's run.
            string gravityKey = shipped.Get("Gravity");
            if (gravityKey == null)
                throw new InvalidOperationException("the shipped [Jolt] section sets no Gravity");
            GravityIni = gravityKey.Trim();
            if (!float.TryParse(GravityIni, NumberStyles.Float, CultureInfo.InvariantCulture, out float parsed)
                || BitConverter.SingleToInt32Bits(parsed) != BitConverter.SingleToInt32Bits(GravityZ))
            {
                throw new InvalidOperationException(
                    "the shipped [Jolt] section's Gravity " + GravityIni + " is not the scene's "
                    + GravityZ.ToString("R", CultureInfo.InvariantCulture));
            }
            // The scenario's own run: no motor is held, so nothing releases and
            // nothing stops at rest, and the box stands on the course's ground.
            if (!double.IsNaN(ReleaseAt))
                throw new InvalidOperationException(
                    "the balloon run released at " + ReleaseAt.ToString("R", CultureInfo.InvariantCulture)
                    + " s; the scenario holds no motor");
            if (StopAtRest)
                throw new InvalidOperationException("the balloon run set a stop-at-rest rule");
            if (MathF.Abs(Position.Z - (Course.Ground + Size.Z * 0.5f + 0.02f)) > 1e-4f)
                throw new InvalidOperationException(
                    "the box stands at " + Position.Z.ToString("R", CultureInfo.InvariantCulture)
                    + " m, not AddBoxOnGround's " + (Course.Ground + Size.Z * 0.5f + 0.02f).ToString("R", CultureInfo.InvariantCulture)
                    + " m on the course's ground");
            // The preset the type's own defaults give: the hover the row is
            // about is on, and its height and efficiency are what the lift and
            // the dead band are measured against.
            float hoverHeight = Float(VehFloatParam.HoverHeight);
            float efficiency = Float(VehFloatParam.HoverEfficiency);
            if (hoverHeight <= 0f || efficiency <= 0f)
                throw new InvalidOperationException(
                    "the balloon's hover is off (height " + hoverHeight.ToString("R", CultureInfo.InvariantCulture)
                    + ", efficiency " + efficiency.ToString("R", CultureInfo.InvariantCulture) + ")");
            // InWorldz's balloon carries ReactToWind and nothing else
            // (VehicleController.cs 3656-3657 over the legacy word's None at
            // 4095); a flag word without it, or with another bit in it, is not
            // the preset the scenario ran under.
            int wind = (int)ExtendedVehicleFlags.ReactToWind;
            if (Flags != wind)
                throw new InvalidOperationException(
                    "the balloon's flag word is " + Flags.ToString("X8", CultureInfo.InvariantCulture)
                    + "; the InWorldz balloon's presets give " + wind.ToString("X8", CultureInfo.InvariantCulture));
        }

        static void Require(string got, string want, string what)
        {
            if (!string.Equals(got, want, StringComparison.Ordinal))
                throw new InvalidOperationException(
                    what + " is " + got + "; the row's balloon channel requires " + want);
        }

        /// <summary>A key the section leaves out takes the module's compiled
        /// default, which the run's own word already says; one it sets must spell
        /// what the run ended up with.</summary>
        static void Same(IConfig shipped, string key, string got)
        {
            string raw = shipped.Get(key);
            if (raw == null)
                return;
            if (!string.Equals(raw.Trim(), got, StringComparison.OrdinalIgnoreCase))
                throw new InvalidOperationException(
                    "the shipped [Jolt] section sets " + key + " = " + raw.Trim()
                    + " and the run ran with " + got);
        }
    }
}