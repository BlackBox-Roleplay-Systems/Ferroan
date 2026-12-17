// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q162 (P3.20c): the carturn recording. It runs the harness's own `carturn`
// scenario (Harness.cs 948-956: VEHICLE_TYPE_CAR with its presets on level
// ground facing east at (165, 85), motor <8,0,0> and angular motor <0,0,1> —
// the forward and the turn key — held for 3 s, then both released, 20 s, stop
// at rest) at physics rate 0 — one physics step per 1/11 s heartbeat, six
// solver collision steps inside each — on the deterministic linux-x64 joltc
// the pin records (origin Rebuilt, joltc 886e0886, Jolt e77f1755), with the
// shipped [Jolt] section (VehicleBehaviour = InWorldz and the effective
// presets the InWorldz legacy set, JoltConfig.cs 305-308) and the injected
// VehicleClock (ClockEpoch 2000-01-01T00:00:00Z; only differences reach the
// controller).
//
// This is the integrated channel the row's angular motor closes on: the motor
// ramp, the hold, the release and the decay of a signed turn, integrated over
// the same ground and clock the boat recording ran (docs/plans/PHASE3-PHYSICS.md,
// the vehicle integrals envelope: at most 2 percent on steady linear speed and
// 3 percent on distance). P3.22a (Q165) cites this same scenario for the car's
// release speed, turn and displacement, and shares the recording with it.
//
// As for boat.txt, the mode words and the box are read off the run itself, not
// transcribed: `CarTurnWatch.Read` takes them from the scene `Harness.Run`
// built and the actor its `Setup` placed while both are still live, and
// `CarTurnWatch.Confirm` refuses to record when any of them is not the stock
// mode the row requires or not a word the shipped section sets for itself.
//
// The run's inputs include both motor vectors and the one schedule HoldMotor
// derives for them (Harness.cs 678-711: the linear and the angular direction
// are sent together at every key repeat and zeroed together once at the hold),
// so a replay feeds the same events at the same heartbeats instead of
// re-deriving them. The summary carries the pin's own figures, plus the turn's
// max tilt and the region-exit time the summary sets after the fact.
//
// Two reads must match. The pinned checkout is not modified.

using System.Globalization;
using System.Security.Cryptography;
using System.Text;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Region.PhysicsModules.Jolt;
using OpenSim.Region.PhysicsModules.Jolt.Harness;
using OpenSim.Region.PhysicsModules.Jolt.Vehicles;
using OpenSim.Region.PhysicsModules.SharedBase;
// The enum `Harness.MakeVehicle` takes (Harness.cs 639, and the scenario's call
// through SetupCar at 827). `OpenSim.Region.PhysicsModules.Jolt.Vehicles`
// declares a second, equal `Vehicle`, and this is the one the harness's own
// scenario names.
using HarnessVehicle = OpenSim.Region.PhysicsModules.SharedBase.Vehicle;

namespace Ferroan.JoltConfigOracle;

static partial class RecordOracle
{
    /// <summary>Q162's carturn channel: the harness `carturn` scenario, read twice.</summary>
    internal static string CarTurnText()
    {
        string first = CaptureCarTurn();
        string second = CaptureCarTurn();
        if (!string.Equals(first, second, StringComparison.Ordinal))
            throw new InvalidOperationException("carturn recording differed between two reads");
        return first;
    }

    static string CaptureCarTurn()
    {
        NativeIdentity native = RequireAnchor();
        Scenario source = Harness.Find("carturn");
        if (source == null)
            throw new InvalidOperationException("the harness has no carturn scenario");
        // `ShippedConfig` is the harness's own default (Harness.cs 122) and this
        // recording's claim, so it is set here rather than left to the default:
        // the run starts from the [Jolt] section of RegionServerDefaults.ini,
        // which 1857-1859 copies into the config the scene loads.
        var options = new HarnessOptions { PhysicsRateHz = 0, ShippedConfig = true };
        // The run's own words. `Harness.Run` hands back only the result and
        // disposes the scene with it, so the read hangs off the scenario's own
        // `Setup`: the pin's Setup places the car first, then this reads the
        // scene and the actor it placed while both are still live. `Find`
        // returns the harness list's own scenario, so its delegate goes back in
        // the `finally` and the list is left as found — for the second read
        // below and for every other channel this oracle writes.
        var watch = new CarTurnWatch();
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
        // options or the scenario's delegates (Harness.cs 1847-1848), and
        // SetupCar sets the release to the first key plus the hold (Harness.cs
        // 837-838; the non-region feed starts the key at 0, so it is the hold).
        double dt = 1.0 / options.RateHz;
        double duration = options.Duration ?? source.DefaultDuration(0f);
        double hold = options.Hold ?? source.DefaultHold(0f);
        double releaseAt = hold;
        (float[] heights, float water) = source.World(0f);
        var text = new StringBuilder();
        text.Append(FormatLine).Append('\n');
        text.Append("channel harness\n");
        text.Append("scenario carturn\n");
        text.Append("baseline ").Append(Baseline).Append('\n');
        text.Append("source VehicleController.cs 1132-1175\n");
        text.Append("source VehicleController.cs 652-729\n");
        text.Append("source VehicleController.cs 777-792\n");
        text.Append("source VehicleController.cs 1546-1635\n");
        text.Append("source VehicleController.cs 3122-3413\n");
        text.Append("source VehicleProperties.cs 1-65 83-104\n");
        text.Append("source VehicleDynamicsState.cs 1-65\n");
        text.Append("source Harness.cs 800-857\n");
        text.Append("source Harness.cs 948-956\n");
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

        // The run's inputs, as the harness ran them.
        text.Append("rate_hz ").Append(options.RateHz.ToString("0.###", CultureInfo.InvariantCulture)).Append('\n');
        text.Append("physics_rate_hz ").Append(options.PhysicsRateHz.ToString("0.###", CultureInfo.InvariantCulture)).Append('\n');
        text.Append("collision_steps ").Append(watch.CollisionSteps.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("heartbeat ").Append(F((float)dt)).Append('\n');
        text.Append("duration ").Append(F((float)duration)).Append('\n');
        text.Append("hold ").Append(F((float)hold)).Append('\n');
        text.Append("key_repeat ").Append(F(options.KeyRepeat)).Append('\n');
        text.Append("release_at ").Append(F((float)releaseAt)).Append('\n');
        text.Append("warm_up 1\n");
        text.Append("stop_at_rest 1\n");
        text.Append("water ").Append(F(water)).Append('\n');
        text.Append("terrain_level ").Append(F(heights[0])).Append('\n');
        text.Append("terrain_rows ").Append(heights.Length.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("terrain_sha256 ").Append(HashBytes(RawBytes(heights))).Append('\n');

        // The box as Setup placed it, read off the actor the run built:
        // AddBoxOnGround sets the centre at the terrain height plus half the box
        // plus 2 cm (Harness.cs 600-603), and AsSimulatorAdds then sets the
        // simulator-default wood material — friction 0.6, restitution 0.5,
        // gravity modifier 1, buoyancy 0 (Harness.cs 478-491) — with AddBox's
        // density 1000. The scenario asks for (2, 1, 0.5) at (165, 85) facing
        // east on the flat course; these are what the actor says it got.
        text.Append("box_size ").Append(F(watch.Size.X)).Append(' ').Append(F(watch.Size.Y)).Append(' ').Append(F(watch.Size.Z)).Append('\n');
        text.Append("box_position ").Append(F(watch.Position.X)).Append(' ').Append(F(watch.Position.Y)).Append(' ').Append(F(watch.Position.Z)).Append('\n');
        text.Append("box_rotation ").Append(F(watch.Rotation.X)).Append(' ').Append(F(watch.Rotation.Y)).Append(' ')
            .Append(F(watch.Rotation.Z)).Append(' ').Append(F(watch.Rotation.W)).Append('\n');
        text.Append("box_density ").Append(F(watch.Density)).Append('\n');
        text.Append("box_friction ").Append(F(watch.Friction)).Append('\n');
        text.Append("box_restitution ").Append(F(watch.Restitution)).Append('\n');
        text.Append("box_gravity_modifier ").Append(F(watch.GravityModifier)).Append('\n');
        text.Append("box_buoyancy ").Append(F(watch.Buoyancy)).Append('\n');
        text.Append("motor ").Append(F(8f)).Append(' ').Append(F(0f)).Append(' ').Append(F(0f)).Append('\n');
        text.Append("angular_motor ").Append(F(0f)).Append(' ').Append(F(0f)).Append(' ').Append(F(1f)).Append('\n');

        // The schedule HoldMotor derives for both motors, which it sends and
        // zeroes together (Harness.cs 678-711): NextKey starts at 0, the keys
        // are re-sent at the first heartbeat whose Now is at or past NextKey and
        // then NextKey advances by KeyRepeat, and the first heartbeat whose Now
        // is at or past Hold zeroes both once. The replay feeds the same
        // heartbeats.
        int frames = (int)Math.Ceiling(duration / dt - 1e-9);
        var sent = new List<int>();
        int releaseBeat = -1;
        double nextKey = 0.0;
        bool released = false;
        for (int k = 0; k < frames && !released; k++)
        {
            double now = k * dt;
            if (now >= hold)
            {
                released = true;
                releaseBeat = k;
                break;
            }
            if (now >= nextKey)
            {
                sent.Add(k);
                nextKey += options.KeyRepeat;
            }
        }
        text.Append("motor_heartbeats ")
            .Append(string.Join(' ', sent.Select(k => k.ToString(CultureInfo.InvariantCulture)))).Append('\n');
        text.Append("motor_release_heartbeat ").Append(releaseBeat.ToString(CultureInfo.InvariantCulture)).Append('\n');

        Summary summary = result.Summary;
        // The scenario's release relation, checked against the pin's own release
        // measurement: SetupCar releases at the first key plus the hold, and a
        // scenario that released elsewhere would make this recording lie about
        // its inputs.
        if (!double.IsNaN(summary.ReleaseT) && Math.Abs(summary.ReleaseT - releaseAt) > 1e-9)
            throw new InvalidOperationException(
                "the carturn scenario released at " + summary.ReleaseT.ToString("R", CultureInfo.InvariantCulture)
                + " s, not at its hold " + releaseAt.ToString("R", CultureInfo.InvariantCulture));
        text.Append("sample_count ").Append(result.Samples.Count.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("frames ").Append(frames.ToString(CultureInfo.InvariantCulture)).Append('\n');
        AppendSummary(text, summary);
        // The turn's own figures: the summary's max tilt over the run, the peak
        // centre height, and when the car left the region (NaN when it never
        // did; the summary sets it after Summarise, Harness.cs 1949).
        text.Append("turn max_tilt=").Append(F(summary.MaxTilt));
        text.Append(" peak_height=").Append(F(summary.PeakHeight));
        text.Append(" left_region_t=").Append(summary.LeftRegionT.ToString("R", CultureInfo.InvariantCulture));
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
            text.Append(" touching=").Append(sample.Touching ? "1" : "0");
            text.Append(" awake_bodies=").Append(sample.Active.ToString(CultureInfo.InvariantCulture));
            text.Append(" height=").Append(F(sample.Height));
            text.Append('\n');
        }
        return text.ToString().Replace("\r\n", "\n");
    }

    /// <summary>The carturn run's own words, read off the scene and the actor the
    /// scenario's `Setup` placed, and the checks that tie them to the shipped
    /// [Jolt] section the harness loaded into that scene and to the mode the row
    /// requires. The reads mirror BoatWatch.Read; the confirmation is the car's
    /// own (the row proves the stock InWorldz car, its type code the one the
    /// scenario's MakeVehicle names).</summary>
    sealed class CarTurnWatch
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

        /// <summary>Reads the run while it is live. `JoltScene.VehicleSettings`
        /// is what `JoltConfig.ToVehicleSettings` (JoltConfig.cs 330-333) handed
        /// the controllers when the loaded section built it (JoltScene.cs 97 and
        /// 406), `CollisionSteps` the solver's count for the step rate the scene
        /// runs at (JoltScene.cs 158 and 473, from `CollisionStepsAt`,
        /// JoltConfig.cs 409-412), and the type code the one `MakeVehicle` put
        /// on the actor (Harness.cs 639-646, through SceneObjectPart's
        /// `PhysActor.VehicleType = type` at 3892). The first two are internal
        /// to the module and the last is internal to the harness's record, so
        /// they are read by reflection, as the other harness recordings read the
        /// scene's own settings.</summary>
        public void Read(Run run)
        {
            if (run.PhysicsScene is not JoltScene scene)
                throw new InvalidOperationException("the carturn run's scene was not Jolt");
            object settings = Member(scene, "VehicleSettings");
            Behaviour = ((VehicleBehaviour)Member(settings, "Behaviour")).ToString();
            Presets = ((VehiclePresetSet)Member(settings, "Presets")).ToString();
            CollisionSteps = (int)Member(scene, "CollisionSteps");
            PhysicsActor actor = run.Actor;
            if (actor == null)
                throw new InvalidOperationException("the carturn scenario placed no actor");
            VehicleType = actor.VehicleType;
            Size = run.ActorSize;
            Position = actor.Position;
            Rotation = actor.Orientation;
            Density = actor.Density;
            Friction = actor.Friction;
            Restitution = actor.Restitution;
            GravityModifier = actor.GravModifier;
            Buoyancy = actor.Buoyancy;
        }

        /// <summary>Refuses to record when the run's words are not the stock
        /// mode the row requires, or not what the shipped section sets for
        /// itself. Every expectation below is the pin's own enum member or the
        /// section's own key, never a transcribed word.</summary>
        public void Confirm(IConfig shipped)
        {
            // The mode the row requires: the stock InWorldz behaviour and, under
            // it with `VehiclePresets` unset, the legacy preset values
            // (JoltConfig.cs 305-308).
            Require(Behaviour, VehicleBehaviour.InWorldz.ToString(), "the run's vehicle behaviour");
            Require(Presets, VehiclePresetSet.Legacy.ToString(), "the run's effective presets");
            // The type code is the enum member the scenario's own `MakeVehicle`
            // call names through SetupCar (Harness.cs 827).
            int car = (int)HarnessVehicle.TYPE_CAR;
            if (VehicleType != car)
                throw new InvalidOperationException(
                    "the actor carries vehicle type " + VehicleType.ToString(CultureInfo.InvariantCulture)
                    + "; the scenario makes " + HarnessVehicle.TYPE_CAR);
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
        }

        static void Require(string got, string want, string what)
        {
            if (!string.Equals(got, want, StringComparison.Ordinal))
                throw new InvalidOperationException(
                    what + " is " + got + "; the row's carturn channel requires " + want);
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
