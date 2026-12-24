// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q166 (P3.22b): the sled recording. It runs the harness's own `sled` scenario
// (Harness.cs 957-972: VEHICLE_TYPE_SLED (1, VehicleConstants.cs 77-81) with
// its presets, let go at rest on the 15 degree slope facing down, no motor,
// 40 s, stop at rest) at physics rate 0 - one physics step per 1/11 s
// heartbeat, six solver collision steps inside each - on the deterministic
// linux-x64 joltc the pin records (origin Rebuilt, joltc 886e0886, Jolt
// e77f1755), with the shipped [Jolt] section (VehicleBehaviour = InWorldz at
// RegionServerDefaults.ini 1503 and the effective presets the InWorldz legacy
// set, JoltConfig.cs 305-308) and the injected VehicleClock (ClockEpoch
// 2000-01-01T00:00:00Z, Harness.cs 1819; only differences reach the
// controller).
//
// This is the integrated channel the row closes on, in the two pieces the row
// names. The stored friction, exact: `sled_contact_friction` is the section's
// own sled key (RegionServerDefaults.ini 1565, parsed bounded at JoltConfig.cs
// 277 and handed to the settings at 351) read off the live scene's settings,
// and the slide runs on a contact whose combined friction is the smaller of the
// two surfaces - a sled under InWorldz carries the friction-min flag when its
// body is registered (JoltPrim.cs 2784-2791 sets it from the type and the
// behaviour, 2794-2801 clears it on restore), the flag lives on the body record
// (JoltPhysicsBackend.cs 5509, behind the setter at 2651-2660) and the pair
// combines with the minimum where a flag is set and the section's average rule
// where neither is (1443-1467). The section sets the sled's contact friction to
// 0, so min(0, whatever the surface carries) is 0 and the slide is unbraked:
// that is what the row's slope measurement needs, and the row's own diagnostic
// writes out why (SledSlideScenario.cs 42-67: two surfaces combine as their
// average, and a wood friction ramp averaged over the course would hold a sled
// against tan 15 degrees).
//
// The slide speed while that friction is in contact: the run's steady window is
// the harness's own `DriveSteady` slope arm (Harness.cs 848-852: the lower part
// of the ramp, a second after the release), and the summary carries the pin's
// mean speed over it. The slide's own law is the controller's exact one-step
// solution of dv/dt under gravity, the friction timescales and the sled's slope
// assist (VehicleController.cs 2746-2768, the assist composed with the gravity
// share at 1402-1412 and ordered "Angular -> Linear -> Sled, BEFORE hover" at
// 1190-1204); the assist is k g sqrt(|sin pitch|) along the nose, a tenth of it
// nose up, and none under the deflection threshold or while the linear motor is
// stalled (2054-2080, the stall gate at 1095-1099). With the friction at 0 the
// row's diagnostic writes the slide out in closed form (SledSlideScenario.cs
// 42-67), and the run's samples are what the replay compares against.
//
// The row's secondary case is `VehiclePresetDriveTests.SecondLife()` (39,
// 43-51), the documented presets at all four rates. It is not the mode this row
// proves and is not recorded here: this channel is the stock InWorldz
// recording, as car.txt and motorcycle.txt are.
//
// # The scenario is the harness's own, unlike the motorcycle channel's
//
// The pin's harness has a `sled` scenario of its own (Harness.cs 957-972; the
// name is unique - `SledScenarios.cs` 179 names the console trace
// `sled-drop`, which `Find` does not match), and this channel runs that one:
// `Harness.Find("sled")` (Harness.cs 1813-1815) returns the harness list's
// scenario and throws if the list no longer names one, so the channel cannot
// quietly keep running an assembly's scenario next to the pin's. The read hangs
// off the scenario's own `Setup` - the pin's Setup places the box, makes the
// vehicle, applies the (empty) override list and sets the release and the stop
// rule - with the delegate restored in a `finally`, as the carturn channel's
// does (CarTurnOracle.cs 85-100). The box is the harness's private `CarSize`
// (Harness.cs 802) at (128, 90) facing south down the slope (the private
// `South`, 781), and the file carries the box as the actor kept it, read off
// the live run: not a transcription.
//
// # The words this channel adds
//
// `gravity` and `gravity_ini` are the scene's own gravity and the section key
// that set it, as balloon.txt and motorcycle.txt carry them. `slope` is the run's
// own (the scenario takes 15 degrees, Harness.cs 961), and `sled_contact_friction`
// and `sled_assist` are the section's two sled keys (RegionServerDefaults.ini
// 1553 and 1565, fields at JoltConfig.cs 82 and 88, built into the settings at
// 347 and 351) read off the live scene's settings by reflection, the way the
// car channel reads its gravity factor off its scene. The `slide` line carries
// the three Summary fields the summary line does not: the max tilt, the peak
// height and when the sled left the region - which is how the 40 s window ends,
// since the course has no ground beyond the region edge (`InRegion`, Harness.cs
// 2082) and the summary forces SleepAfter to NaN for a run that left (Harness.cs
// 1949-1953). `Confirm` refuses to record a sled that never left the region or
// whose steady window carried no sample: the row closes on the slide speed
// while the friction is in contact, and a run without either says nothing.
//
// The effective parameter set is the whole of it: every `VehFloatParam` and
// every `VehVectorParam` in declaration order (VehicleProperties.cs 82-125),
// read off the live controller. The attract and balloon channels leave out the
// six InWorldz extensions those rows do not turn on; the sled's legacy preset
// writes all of them (VehicleController.cs 3834-3849, the type's case at
// 3817-3852), so a list with holes would not be the sled's set, as the
// motorcycle channel found for its own two.
//
// Two reads must match. The pinned checkout is not modified.

using System;
using System.Globalization;
using System.Linq;
using System.Text;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Region.PhysicsModules.Jolt;
using OpenSim.Region.PhysicsModules.Jolt.Harness;
using OpenSim.Region.PhysicsModules.Jolt.Vehicles;
using OpenSim.Region.PhysicsModules.SharedBase;
// The enum `Harness.MakeVehicle` and the harness's own scenario take (Harness.cs
// 639 and 966). `OpenSim.Region.PhysicsModules.Jolt.Vehicles` declares a
// second, equal `Vehicle`, and this is the one the harness's own calls name.
using HarnessVehicle = OpenSim.Region.PhysicsModules.SharedBase.Vehicle;

namespace Ferroan.JoltConfigOracle;

static partial class RecordOracle
{
    /// <summary>Q166's sled channel, read twice.</summary>
    internal static string SledText()
    {
        string first = CaptureSled();
        string second = CaptureSled();
        if (!string.Equals(first, second, StringComparison.Ordinal))
            throw new InvalidOperationException("sled recording differed between two reads");
        return first;
    }

    /// <summary>The whole of `VehFloatParam`, in declaration order
    /// (VehicleProperties.cs 82-104). The sled's legacy preset writes all six
    /// InWorldz extensions (VehicleController.cs 3834-3849), so its recording
    /// carries them.</summary>
    static (string Name, VehFloatParam Key)[] SledFloats =>
        Enum.GetValues<VehFloatParam>().Select(key => (key.ToString(), key)).ToArray();

    /// <summary>The whole of `VehVectorParam`, in declaration order
    /// (VehicleProperties.cs 111-125).</summary>
    static (string Name, VehVectorParam Key)[] SledVecs =>
        Enum.GetValues<VehVectorParam>().Select(key => (key.ToString(), key)).ToArray();

    static string CaptureSled()
    {
        NativeIdentity native = RequireAnchor();
        // The harness's own sled scenario. `Find` returns the harness list's
        // scenario and throws when the list no longer names one, so the
        // channel runs the pin's run and nothing of this assembly's.
        Scenario source = Harness.Find("sled");
        if (source == null)
            throw new InvalidOperationException("the harness has no sled scenario");
        // `ShippedConfig` is the harness's own default (Harness.cs 122) and this
        // recording's claim, so it is set here rather than left to the default:
        // the run starts from the [Jolt] section of RegionServerDefaults.ini,
        // which 1857-1859 copies into the config the scene loads.
        var options = new HarnessOptions { PhysicsRateHz = 0, ShippedConfig = true };
        // The run's own words. `Harness.Run` hands back only the result and
        // disposes the scene with it, so the read hangs off the scenario's own
        // `Setup`: the pin's Setup places the box first, then this reads the
        // scene and the actor it placed while both are still live. `Find`
        // returns the harness list's own scenario, so its delegate goes back in
        // the `finally` and the list is left as found - for the second read
        // below and for every other channel this oracle writes.
        var watch = new SledWatch();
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
        watch.Confirm(shipped, source, result);

        // The run's own constants, read off the run: `Harness.Run` takes the
        // slope, the duration and the hold from the options or the scenario's
        // delegates (Harness.cs 1842-1848), and the scenario's Setup sets the
        // release and the stop rule (963-969).
        double dt = watch.Dt;
        double duration = watch.Duration;
        double hold = watch.Hold;
        (float[] heights, float water) = source.World(watch.Slope);
        var text = new StringBuilder();
        text.Append(FormatLine).Append('\n');
        text.Append("channel harness\n");
        text.Append("scenario sled\n");
        text.Append("baseline ").Append(Baseline).Append('\n');
        AppendSledSources(text);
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
        // key that set it. Then the section's two sled keys, read off the live
        // settings: the contact friction the slide runs on and the slope assist
        // that pushes it down.
        text.Append("gravity ").Append(F(watch.GravityX)).Append(' ').Append(F(watch.GravityY))
            .Append(' ').Append(F(watch.GravityZ)).Append('\n');
        text.Append("gravity_ini ").Append(watch.GravityIni).Append('\n');
        text.Append("sled_contact_friction ").Append(F(watch.SledContactFriction)).Append('\n');
        text.Append("sled_assist ").Append(F(watch.SledAssist)).Append('\n');

        // The run's inputs, as the harness ran them.
        text.Append("rate_hz ").Append(options.RateHz.ToString("0.###", CultureInfo.InvariantCulture)).Append('\n');
        text.Append("physics_rate_hz ").Append(options.PhysicsRateHz.ToString("0.###", CultureInfo.InvariantCulture)).Append('\n');
        text.Append("collision_steps ").Append(watch.CollisionSteps.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("heartbeat ").Append(F((float)dt)).Append('\n');
        text.Append("duration ").Append(F((float)duration)).Append('\n');
        text.Append("hold ").Append(F((float)hold)).Append('\n');
        text.Append("key_repeat ").Append(F(options.KeyRepeat)).Append('\n');
        text.Append("release_at ").Append(F((float)watch.ReleaseAt)).Append('\n');
        text.Append("warm_up ").Append(options.WarmUpStep ? "1" : "0").Append('\n');
        text.Append("stop_at_rest ").Append(watch.StopAtRest ? "1" : "0").Append('\n');
        text.Append("slope ").Append(F(watch.Slope)).Append('\n');
        text.Append("water ").Append(F(water)).Append('\n');
        text.Append("terrain_level ").Append(F(heights[0])).Append('\n');
        text.Append("terrain_rows ").Append(heights.Length.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("terrain_sha256 ").Append(HashBytes(RawBytes(heights))).Append('\n');

        // The box as Setup placed it, read off the actor the run built.
        text.Append("box_size ").Append(F(watch.Size.X)).Append(' ').Append(F(watch.Size.Y)).Append(' ').Append(F(watch.Size.Z)).Append('\n');
        text.Append("box_position ").Append(F(watch.Position.X)).Append(' ').Append(F(watch.Position.Y)).Append(' ').Append(F(watch.Position.Z)).Append('\n');
        text.Append("box_rotation ").Append(F(watch.Rotation.X)).Append(' ').Append(F(watch.Rotation.Y)).Append(' ')
            .Append(F(watch.Rotation.Z)).Append(' ').Append(F(watch.Rotation.W)).Append('\n');
        text.Append("box_density ").Append(F(watch.Density)).Append('\n');
        text.Append("box_friction ").Append(F(watch.Friction)).Append('\n');
        text.Append("box_restitution ").Append(F(watch.Restitution)).Append('\n');
        text.Append("box_gravity_modifier ").Append(F(watch.GravityModifier)).Append('\n');
        text.Append("box_buoyancy ").Append(F(watch.Buoyancy)).Append('\n');

        // The exact corrective commands: the whole effective parameter set the
        // controller holds when the run starts, as the controller itself
        // answers. The replay issues the same commands and holds its own
        // controller to these words.
        text.Append("vehicle_floats ");
        text.Append(string.Join(' ', SledFloats.Select(pair =>
            pair.Name + "=" + F(watch.Float(pair.Key)))));
        text.Append('\n');
        text.Append("vehicle_vecs ");
        text.Append(string.Join(' ', SledVecs.Select(pair =>
        {
            Vector3 v = watch.Vector(pair.Key);
            return pair.Name + "=" + F(v.X) + "-" + F(v.Y) + "-" + F(v.Z);
        })));
        text.Append('\n');
        text.Append("vehicle_flags ").Append(watch.Flags.ToString("X8", CultureInfo.InvariantCulture)).Append('\n');

        // The window is the scenario's 40 s of heartbeats, and the run ends on
        // the first sample outside the region (Harness.cs 1925-1928), which is
        // how a frictionless sled's slide ends: both words are the run's own.
        int frames = (int)Math.Ceiling(duration / dt - 1e-9);
        if (result.Samples.Count == 0)
            throw new InvalidOperationException("the sled run carried no samples");
        text.Append("sample_count ").Append(result.Samples.Count.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("frames ").Append(frames.ToString(CultureInfo.InvariantCulture)).Append('\n');
        AppendSummary(text, result.Summary);
        // The slide's own figures: the summary's max tilt and peak height, and
        // when the sled left the region (the summary sets it after Summarise,
        // Harness.cs 1949).
        text.Append("slide max_tilt=").Append(F(result.Summary.MaxTilt));
        text.Append(" peak_height=").Append(F(result.Summary.PeakHeight));
        text.Append(" left_region_t=").Append(result.Summary.LeftRegionT.ToString("R", CultureInfo.InvariantCulture));
        text.Append('\n');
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

    /// <summary>The spans the row's own citations name at Pin9
    /// 41f18f983b, plus the spans this channel's run reaches. Every one was
    /// read at that revision; where the row's cell names a span that lands
    /// elsewhere here, the file names what is there instead, as
    /// `docs/found/Q166.md` records.</summary>
    static void AppendSledSources(StringBuilder text)
    {
        text.Append("source VehicleConstants.cs 77-81\n");
        text.Append("source VehicleController.cs 471-508\n");
        text.Append("source VehicleController.cs 1095-1099\n");
        text.Append("source VehicleController.cs 1190-1204\n");
        text.Append("source VehicleController.cs 1402-1412\n");
        text.Append("source VehicleController.cs 2054-2080\n");
        text.Append("source VehicleController.cs 2746-2768\n");
        text.Append("source VehicleController.cs 3817-3852\n");
        text.Append("source VehicleController.cs 4114-4131\n");
        text.Append("source VehicleProperties.cs 82-125\n");
        text.Append("source VehicleSettings.cs 145-147 161\n");
        text.Append("source JoltConfig.cs 82 88 265 277 305-308 347 351 409-412\n");
        text.Append("source JoltPrim.cs 2777-2801\n");
        text.Append("source JoltPhysicsBackend.cs 1443-1467 2651-2660 5509\n");
        text.Append("source RegionServerDefaults.ini 1411 1503 1512 1553 1558 1563-1565 1633 1637\n");
        text.Append("source Harness.cs 385-389\n");
        text.Append("source Harness.cs 584\n");
        text.Append("source Harness.cs 598-603\n");
        text.Append("source Harness.cs 639-645\n");
        text.Append("source Harness.cs 749-775\n");
        text.Append("source Harness.cs 781 802\n");
        text.Append("source Harness.cs 848-852\n");
        text.Append("source Harness.cs 957-972\n");
        text.Append("source Harness.cs 1813-1819\n");
        text.Append("source Harness.cs 1840-1953\n");
        text.Append("source Harness.cs 2082\n");
        text.Append("source Harness.cs 2097-2170\n");
        text.Append("source SledSlideScenario.cs 42-67\n");
        text.Append("source VehiclePresetDriveTests.cs 39 43-51\n");
    }

    /// <summary>The sled run's own words, read off the scene, the actor and the
    /// controller its `Setup` left, and the checks that tie them to the shipped
    /// [Jolt] section the harness loaded into that scene, to the scenario the
    /// run took, and to the mode the row requires. Every expectation below is
    /// the pin's own enum member, const or the section's own key, never a
    /// transcribed word.</summary>
    sealed class SledWatch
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

        /// <summary>The section's two sled keys as the live settings carry
        /// them, and the run's own slope, duration, hold and heartbeat.</summary>
        public float SledContactFriction;
        public float SledAssist;
        public float Slope;
        public float Duration;
        public float Hold;
        public double Dt;

        /// <summary>Where the harness's own `AddBoxOnGround` puts the box on a
        /// slope (Harness.cs 598-603), recomputed at read time so `Confirm` can
        /// refuse a box that is not where the placement puts it.</summary>
        public float StandZ;

        /// <summary>The effective parameter set, as the controller answers it.</summary>
        public readonly Dictionary<VehFloatParam, float> FloatValues = new();
        public readonly Dictionary<VehVectorParam, Vector3> VecValues = new();
        public int Flags;

        private VehicleController controller;

        public float Float(VehFloatParam key) => FloatValues[key];
        public Vector3 Vector(VehVectorParam key) => VecValues[key];

        /// <summary>Reads the run while it is live, from the scene, the actor
        /// and the controller the scenario's `MakeVehicle` left. The scene words
        /// are internal to the module and the controller field is private to the
        /// actor, so they are read by reflection, as the other harness
        /// recordings read the scene's own settings.</summary>
        public void Read(Run run)
        {
            if (run.PhysicsScene is not JoltScene scene)
                throw new InvalidOperationException("the sled run's scene was not Jolt");
            object settings = Member(scene, "VehicleSettings");
            Behaviour = ((VehicleBehaviour)Member(settings, "Behaviour")).ToString();
            Presets = ((VehiclePresetSet)Member(settings, "Presets")).ToString();
            CollisionSteps = (int)Member(scene, "CollisionSteps");
            object gravity = Member(scene, "DefaultGravity");
            GravityX = Component(gravity, "X");
            GravityY = Component(gravity, "Y");
            GravityZ = Component(gravity, "Z");
            SledContactFriction = (float)Member(settings, "SledContactFriction");
            SledAssist = (float)Member(settings, "SledAssist");
            Slope = run.Slope;
            Duration = run.Duration;
            Hold = run.Hold;
            Dt = run.Dt;
            PhysicsActor actor = run.Actor;
            if (actor == null)
                throw new InvalidOperationException("the sled scenario placed no actor");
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
            // AddBoxOnGround's own expression (Harness.cs 598-603): the terrain
            // under the centre, plus half the box, plus the lift that clears the
            // slope under its length, plus the 2 cm. The actor has not moved -
            // the read runs inside `Setup`, before the first step - so this is
            // where the placement put it.
            StandZ = run.GroundAt(Position.X, Position.Y) + Size.Z * 0.5f
                + (Slope > 0f ? MathF.Max(Size.X, Size.Y) * 0.5f * MathF.Tan(Slope * MathF.PI / 180f) : 0f)
                + 0.02f;
            controller = (VehicleController)Member(actor, "_vehicle");
            if (controller == null)
                throw new InvalidOperationException("the actor carries no vehicle controller");
            foreach ((string name, VehFloatParam key) in SledFloats)
                FloatValues[key] = controller.GetFloatParam(key);
            foreach ((string name, VehVectorParam key) in SledVecs)
                VecValues[key] = controller.GetVecParam(key);
            object props = Member(controller, "_props");
            Flags = (int)(ExtendedVehicleFlags)Member(props, "Flags");
        }

        /// <summary>Refuses to record when the run's words are not the stock
        /// mode the row requires, not what the shipped section sets for itself,
        /// not the scenario the run took, or not the slide the row closes on.
        /// Every expectation below is the pin's own enum member, const or the
        /// section's own key, never a transcribed word.</summary>
        public void Confirm(IConfig shipped, Scenario source, RunResult result)
        {
            if (result.Samples.Count == 0)
                throw new InvalidOperationException("the sled run carried no samples");
            // The mode the row requires: the stock InWorldz behaviour and, under
            // it with `VehiclePresets` unset, the legacy preset values
            // (JoltConfig.cs 305-308).
            Require(Behaviour, VehicleBehaviour.InWorldz.ToString(), "the run's vehicle behaviour");
            Require(Presets, VehiclePresetSet.Legacy.ToString(), "the run's effective presets");
            // The type code is the enum member the scenario's own `MakeVehicle`
            // call names through the harness's list (Harness.cs 966), which is
            // InWorldz's VEHICLE_TYPE_SLED (VehicleConstants.cs 77-81).
            int sled = (int)HarnessVehicle.TYPE_SLED;
            if (VehicleType != sled)
                throw new InvalidOperationException(
                    "the actor carries vehicle type " + VehicleType.ToString(CultureInfo.InvariantCulture)
                    + "; the scenario makes " + HarnessVehicle.TYPE_SLED);
            // The section's own spellings, where it sets one. Both sled keys are
            // set (RegionServerDefaults.ini 1553 and 1565), so both bite: the
            // row closes on the stored friction, and a section that stopped
            // setting it has to be seen here rather than read off the run's word
            // alone.
            Same(shipped, "VehicleBehaviour", Behaviour);
            Same(shipped, "VehiclePresets", Presets);
            Same(shipped, "SledContactFriction", SledContactFriction.ToString("R", CultureInfo.InvariantCulture));
            Same(shipped, "VehicleSledAssist", SledAssist.ToString("R", CultureInfo.InvariantCulture));
            string steps = shipped.Get("CollisionSteps");
            if (steps == null
                || !int.TryParse(steps.Trim(), NumberStyles.Integer, CultureInfo.InvariantCulture, out int want)
                || want != CollisionSteps)
            {
                throw new InvalidOperationException(
                    "the shipped [Jolt] section sets CollisionSteps " + (steps ?? "nothing")
                    + " and the run solved with " + CollisionSteps.ToString(CultureInfo.InvariantCulture));
            }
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
            // The scenario's own shape: it takes the slope, and the run ran
            // exactly its own (Harness.cs 1842).
            if (!source.UsesSlope)
                throw new InvalidOperationException("the harness's sled scenario no longer takes a slope");
            if (source.Slopes == null || source.Slopes.Length != 1)
                throw new InvalidOperationException(
                    "the harness's sled scenario no longer names exactly one slope");
            if (BitConverter.SingleToInt32Bits(source.Slopes[0]) != BitConverter.SingleToInt32Bits(Slope))
                throw new InvalidOperationException(
                    "the run ran at " + Slope.ToString("R", CultureInfo.InvariantCulture)
                    + " degrees, not the scenario's own "
                    + source.Slopes[0].ToString("R", CultureInfo.InvariantCulture));
            // Let go at rest, and the stop rule the scenario sets (963-969).
            if (!BitConverter.DoubleToInt64Bits(ReleaseAt).Equals(BitConverter.DoubleToInt64Bits(0.0)))
                throw new InvalidOperationException(
                    "the sled run released at " + ReleaseAt.ToString("R", CultureInfo.InvariantCulture)
                    + " s; the scenario lets it go at rest");
            if (!StopAtRest)
                throw new InvalidOperationException("the sled run set no stop-at-rest rule");
            // The box stands where the harness's own `AddBoxOnGround` puts it on
            // the slope (Harness.cs 598-603).
            if (MathF.Abs(Position.Z - StandZ) > 1e-4f)
                throw new InvalidOperationException(
                    "the box stands at " + Position.Z.ToString("R", CultureInfo.InvariantCulture)
                    + " m, not AddBoxOnGround's " + StandZ.ToString("R", CultureInfo.InvariantCulture)
                    + " m on the slope under it");
            // The type's own flag word this channel's case depends on: the
            // preset's three members combined (VehicleController.cs 3851), not
            // the bits they hold. A sled that did not carry them is not the
            // preset the row closes on.
            int flags = (int)(ExtendedVehicleFlags.NoDeflectionUp
                | ExtendedVehicleFlags.LimitRollOnly
                | ExtendedVehicleFlags.LimitMotorUp);
            if (Flags != flags)
                throw new InvalidOperationException(
                    "the sled's flag word is " + Flags.ToString("X8", CultureInfo.InvariantCulture)
                    + "; the InWorldz sled's presets give " + flags.ToString("X8", CultureInfo.InvariantCulture));
            // The slide the row closes on: the run ends by leaving the region -
            // there is no ground beyond the edge (Harness.cs 2082) - and the
            // steady window carried a sample, so the summary's slide speed is
            // the pin's own figure over the ramp's lower part (848-852).
            if (double.IsNaN(result.Summary.LeftRegionT))
                throw new InvalidOperationException(
                    "the sled never left the region; the row's slide is measured to the region's edge");
            if (float.IsNaN(result.Summary.SteadySpeed))
                throw new InvalidOperationException(
                    "the sled's steady window carried no sample; the row closes on the slide speed in contact");
        }

        static void Require(string got, string want, string what)
        {
            if (!string.Equals(got, want, StringComparison.Ordinal))
                throw new InvalidOperationException(
                    what + " is " + got + "; the row's sled channel requires " + want);
        }

        /// <summary>A key the section leaves out takes the module's compiled
        /// default, which the run's own word already says; one it sets must
        /// spell what the run ended up with.</summary>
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