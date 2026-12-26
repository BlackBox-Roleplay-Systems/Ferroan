// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q205 (P3.85): the four crash channels — crash-wall, crash-box, crash-headon
// and crash-drop, the scenarios the row closes on.
//
// The row's own citation is VehicleRestAndCrashTests.cs 73-91: for each of the
// four it asserts NonFinite 0, an impact seen (ImpactT not NaN), Tunneled 0,
// Penetration within MaxPenetration 0.5 (line 71) and LeavingSpeed within
// ArrivalSpeed * (1 + LeavingMargin) with LeavingMargin 0.05 (line 70) — outgoing
// speed at most 1.05 times incoming. Its Run helper calls .SecondLife() (line
// 22). The row instead names the stock recording ("the stock recording runs
// VehicleBehaviour = InWorldz", and the Second Life case "is not the mode this
// row proves"), and as in car.txt the Second Life numeric table is not published
// here. These are the stock runs: the pin's default rate 11, PhysicsStepRate 0,
// the shipped [Jolt] section, and CrashWatch.Confirm refuses any other mode. The
// 45 Hz arm and the variant runs (CrashSpeed, CrashOffset, CrashAngle;
// VehicleRestAndCrashTests.cs 100-126) are not recorded here, and the capture
// refuses a non-empty RunResult.Variant so a variant cannot slip in.
//
// No other channel carries the collision reduction, and it is where the row's
// claim lives. Each of the four is a Scenario with a Gap and a PassedThrough
// (Harness.cs 1523-1595), so Harness.Run reduces the run itself
// (SummariseCollision, Harness.cs 2172-2227) and the Summary carries ImpactT,
// ArrivalSpeed, LeavingSpeed, Penetration, Tunneled, CrashRise, PushRangeEarly,
// PushRangeLate, PushPenetration and NonFinite (Harness.cs 224-284). The
// `collision` line records every one as exact bits, with `leaving_delay` and
// `contact_gap` the pin's own constants (2077, 2080), and every sample line
// carries both bodies: the car's pose, velocity, angular velocity, rotation,
// contact, awake count and height; the other body's position, velocity and
// rotation; and the pin's own per-sample Speed and OtherSpeed (218, 220).
//
// The gap itself is not recorded, and a port cannot recompute it: it is the
// harness's own geometry — GapToOther over the two boxes' face normals and cross
// products (2045-2062) for the wall, the box and the head-on, GapBelow against
// the terrain for the drop (2073-2074), whose PassedThrough reads the live
// scene's terrain that Harness.Run disposes with the result (1976). What the
// recording leaves to the reader is the reduction's two speed windows, which need
// nothing but the impact time and the recorded speeds: ArrivalSpeed is the
// largest speed of either body over the samples before the impact, LeavingSpeed
// the largest over the samples from LeavingDelay - 1e-9 to 1.0 + 1e-9 after it
// (2194-2196 and 2209-2210). The Rust side performs that selection and requires
// it to land on the recorded figures, so the trace and the summary witness each
// other instead of one repeating the other.
//
// The mode words, the box and the second object are read off the run itself, not
// transcribed: CrashWatch.Read takes them from the scene Harness.Run built and
// the actors its Setup placed while both are still live. `material_pins false` is
// read off MaterialPins.Enabled (MaterialPins.cs 21-31) and confirmed: the cited
// test's 11-versus-45 comparison pins the module's material keys for its
// crash-headon arm (VehicleRestAndCrashTests.cs 139-142), and these four
// scenarios run on the shipped defaults, as the row's own cited test does — its
// Run helper sets no pin (20-26).
//
// Two reads must match. The pinned checkout is not modified.

using System.Globalization;
using System.Text;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Region.PhysicsModules.Jolt;
using OpenSim.Region.PhysicsModules.Jolt.Harness;
using OpenSim.Region.PhysicsModules.Jolt.Vehicles;
using OpenSim.Region.PhysicsModules.SharedBase;
// The enum `Harness.MakeVehicle` takes, as in CarOracle.cs: the harness's
// scenario names this one.
using HarnessVehicle = OpenSim.Region.PhysicsModules.SharedBase.Vehicle;

namespace Ferroan.JoltConfigOracle;

static partial class RecordOracle
{
    /// <summary>Q205's crash-wall channel: the car held into a fixed 1 m wall.</summary>
    internal static string CrashWallText() => CaptureCrash("crash-wall");

    /// <summary>Q205's crash-box channel: the car held into a 1 m box at rest.</summary>
    internal static string CrashBoxText() => CaptureCrash("crash-box");

    /// <summary>Q205's crash-headon channel: two cars 60 m apart, both driven.</summary>
    internal static string CrashHeadonText() => CaptureCrash("crash-headon");

    /// <summary>Q205's crash-drop channel: the car let fall from 2 m, no motor.</summary>
    internal static string CrashDropText() => CaptureCrash("crash-drop");

    static string CaptureCrash(string scenario)
    {
        string first = CaptureCrashOnce(scenario);
        string second = CaptureCrashOnce(scenario);
        if (!string.Equals(first, second, StringComparison.Ordinal))
            throw new InvalidOperationException(scenario + " recording differed between two reads");
        return first;
    }

    static string CaptureCrashOnce(string name)
    {
        NativeIdentity native = RequireAnchor();
        Scenario source = Harness.Find(name);
        // All four are collision scenarios: Harness.Summarise runs
        // SummariseCollision only when the scenario carries a Gap (Harness.cs
        // 2165-2166), and every collision word this channel records comes from
        // it. A scenario that lost its gap or its pass-through test would leave
        // those words NaN, so the capture refuses rather than write a channel
        // that says nothing about a crash.
        if (source.Gap == null || source.PassedThrough == null)
            throw new InvalidOperationException(name + " carries no gap or no pass-through test");
        // `ShippedConfig` is the harness's own default (Harness.cs 122) and this
        // recording's claim, as in car.txt: the run starts from the [Jolt] section
        // of RegionServerDefaults.ini. `PhysicsRateHz = 0` is one physics step per
        // heartbeat, with the section's own collision steps inside it.
        var options = new HarnessOptions { PhysicsRateHz = 0, ShippedConfig = true };
        // The run's own words, read while it is live. `Harness.Run` hands back
        // only the result and disposes the scene with it (Harness.cs 1976), so
        // the read hangs off the scenario's own `Setup`: by the time it returns
        // the car, the second object, the duration, the hold and the release are
        // all in place, and `Find` returns the harness list's own scenario, so
        // the delegate goes back in the `finally` and the list is left as found —
        // for the second read below and for every other channel this oracle
        // writes.
        var watch = new CrashWatch();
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
        // A variant run is a different recording (the CrashVariants test drives
        // CrashSpeed, CrashOffset and CrashAngle); these four channels are the
        // stock options the row names.
        if (!string.IsNullOrEmpty(result.Variant))
            throw new InvalidOperationException(name + " ran as variant " + result.Variant + "; the channel records the stock options");

        (float[] heights, float water) = source.World(0f);
        double dt = watch.Dt;
        double duration = watch.Duration;
        var text = new StringBuilder();
        text.Append(FormatLine).Append('\n');
        text.Append("channel harness\n");
        text.Append("scenario ").Append(name).Append('\n');
        text.Append("baseline ").Append(Baseline).Append('\n');
        text.Append("source VehicleRestAndCrashTests.cs 20-26 69-71 73-91\n");
        text.Append("source Harness.cs 1523-1595\n");
        text.Append("source Harness.cs 1804-1811\n");
        text.Append("source Harness.cs 552-561 587-603\n");
        text.Append("source Harness.cs 678-711\n");
        text.Append("source Harness.cs 214-221 224-284\n");
        text.Append("source Harness.cs 2030-2080\n");
        text.Append("source Harness.cs 2172-2227\n");
        text.Append("source Harness.cs 802 1599-1604 1611\n");
        text.Append("source MaterialPins.cs 21-31\n");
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
        // The module's material keys, unpinned for these four (MaterialPins.cs
        // 21-31): the run the row names, not the pinned arm of the cited test's
        // 11-versus-45 comparison.
        text.Append("material_pins ").Append(watch.Pinned ? "true" : "false").Append('\n');
        text.Append("ground_gravity_factor ").Append(F(watch.GroundGravity)).Append('\n');

        // The run's inputs, as the harness ran them: read off the run's own
        // Duration, Hold and Dt, which Harness.Run takes from the options or the
        // scenario's delegates before Setup (Harness.cs 1843-1850).
        text.Append("rate_hz ").Append(result.RateHz.ToString("0.###", CultureInfo.InvariantCulture)).Append('\n');
        text.Append("physics_rate_hz ").Append(options.PhysicsRateHz.ToString("0.###", CultureInfo.InvariantCulture)).Append('\n');
        text.Append("collision_steps ").Append(watch.CollisionSteps.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("heartbeat ").Append(F((float)dt)).Append('\n');
        text.Append("duration ").Append(F((float)duration)).Append('\n');
        text.Append("hold ").Append(F((float)watch.Hold)).Append('\n');
        text.Append("key_repeat ").Append(F(options.KeyRepeat)).Append('\n');
        // The release the run itself was given: the three driven scenarios release
        // at the hold, which is past their duration, and crash-drop at
        // AttractStart (Harness.cs 1582, 1611), when its Input drops the buoyancy
        // the car was added with (1580, 1585-1592). With `motor_held 0` this is
        // the buoyancy's release; with `motor_held 1` it is the motor's.
        text.Append("release_at ").Append(watch.ReleaseAt.ToString("R", CultureInfo.InvariantCulture)).Append('\n');
        text.Append("warm_up ").Append(options.WarmUpStep ? "1" : "0").Append('\n');
        text.Append("stop_at_rest ").Append(watch.StopAtRest ? "1" : "0").Append('\n');
        text.Append("slope ").Append(F(result.SlopeDeg)).Append('\n');
        text.Append("water ").Append(F(water)).Append('\n');
        text.Append("terrain_level ").Append(F(heights[0])).Append('\n');
        text.Append("terrain_rows ").Append(heights.Length.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("terrain_sha256 ").Append(HashBytes(RawBytes(heights))).Append('\n');
        // The three keys the scenario's own geometry and motor scale take
        // (Harness.cs 1576-1578, 1600, 1806). All three are at their defaults
        // here, which is what `RunResult.Variant` being empty above says.
        text.Append("crash_speed ").Append(F(options.CrashSpeed)).Append('\n');
        text.Append("crash_offset ").Append(F(options.CrashOffset)).Append('\n');
        text.Append("crash_angle ").Append(F(options.CrashAngle)).Append('\n');

        // The car as Setup placed it, read off the actor the run built:
        // SetupCrashCar adds the (2, 1, 0.5) box on the ground at (100, 85 +
        // offset) yawed by the crash angle (Harness.cs 1804-1811, 802), and
        // crash-drop adds the same box at (128 + offset, 128) a drop above the
        // ground and pitched by the crash angle (1576-1578). AsSimulatorAdds then
        // sets the simulator-default wood material and AddBox's density 1000.
        text.Append("box_size ").Append(F(watch.Size.X)).Append(' ').Append(F(watch.Size.Y)).Append(' ').Append(F(watch.Size.Z)).Append('\n');
        text.Append("box_position ").Append(F(watch.Position.X)).Append(' ').Append(F(watch.Position.Y)).Append(' ').Append(F(watch.Position.Z)).Append('\n');
        text.Append("box_rotation ").Append(F(watch.Rotation.X)).Append(' ').Append(F(watch.Rotation.Y)).Append(' ')
            .Append(F(watch.Rotation.Z)).Append(' ').Append(F(watch.Rotation.W)).Append('\n');
        text.Append("box_density ").Append(F(watch.Density)).Append('\n');
        text.Append("box_friction ").Append(F(watch.Friction)).Append('\n');
        text.Append("box_restitution ").Append(F(watch.Restitution)).Append('\n');
        text.Append("box_gravity_modifier ").Append(F(watch.GravityModifier)).Append('\n');
        text.Append("box_buoyancy ").Append(F(watch.Buoyancy)).Append('\n');

        // What the car hits, read off the actor `AddOtherBox` built (Harness.cs
        // 552-561): the wall is not physical and the box and the second car are,
        // and the head-on's second car is a vehicle driven with the first
        // (1562-1563). crash-drop has no second object at all: its
        // gap is the terrain under it, so these words are the defaults and
        // `has_other 0` says which.
        text.Append("has_other ").Append(watch.HasOther ? "1" : "0").Append('\n');
        text.Append("other_size ").Append(F(watch.OtherSize.X)).Append(' ').Append(F(watch.OtherSize.Y)).Append(' ').Append(F(watch.OtherSize.Z)).Append('\n');
        text.Append("other_position ").Append(F(watch.OtherPosition.X)).Append(' ').Append(F(watch.OtherPosition.Y)).Append(' ').Append(F(watch.OtherPosition.Z)).Append('\n');
        text.Append("other_rotation ").Append(F(watch.OtherRotation.X)).Append(' ').Append(F(watch.OtherRotation.Y)).Append(' ')
            .Append(F(watch.OtherRotation.Z)).Append(' ').Append(F(watch.OtherRotation.W)).Append('\n');
        text.Append("other_physical ").Append(watch.OtherPhysical ? "1" : "0").Append('\n');
        text.Append("other_vehicle_type ").Append(watch.HasOther ? watch.OtherVehicleType.ToString(CultureInfo.InvariantCulture) : "-1").Append('\n');
        text.Append("other_driven ").Append(watch.OtherDriven.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("other_density ").Append(F(watch.OtherDensity)).Append('\n');
        text.Append("other_friction ").Append(F(watch.OtherFriction)).Append('\n');
        text.Append("other_restitution ").Append(F(watch.OtherRestitution)).Append('\n');
        text.Append("other_gravity_modifier ").Append(F(watch.OtherGravityModifier)).Append('\n');
        text.Append("other_buoyancy ").Append(F(watch.OtherBuoyancy)).Append('\n');

        // The motor. The three driven scenarios hold `CrashMotor * CrashSpeed`,
        // (20, 0, 0) at the default speed (Harness.cs 1599-1600), re-sent at
        // every key repeat and zeroed once at the hold (`HoldMotor`, 678-711, and
        // the NextKey 0 `SetupCrashCar` starts from, 1809). crash-drop sends no
        // motor at all: its Input only drops the buoyancy (1585-1592). The
        // schedule below is the one `HoldMotor` derives, which a replay feeds the
        // same heartbeats of; `motor_release_heartbeat -1` is a hold past the
        // run's duration.
        bool motorHeld = name != "crash-drop";
        text.Append("motor_held ").Append(motorHeld ? "1" : "0").Append('\n');
        text.Append("motor ").Append(F(motorHeld ? 20f * options.CrashSpeed : 0f)).Append(' ')
            .Append(F(0f)).Append(' ').Append(F(0f)).Append('\n');
        text.Append("angular_motor_held 0\n");
        int frames = (int)Math.Ceiling(duration / dt - 1e-9);
        var sent = new List<int>();
        int releaseBeat = -1;
        double nextKey = 0.0;
        bool released = false;
        if (motorHeld)
        {
            for (int k = 0; k < frames && !released; k++)
            {
                double now = k * dt;
                if (now >= watch.Hold)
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
        }
        text.Append("motor_heartbeats ")
            .Append(string.Join(' ', sent.Select(k => k.ToString(CultureInfo.InvariantCulture)))).Append('\n');
        text.Append("motor_release_heartbeat ").Append(releaseBeat.ToString(CultureInfo.InvariantCulture)).Append('\n');

        Summary summary = result.Summary;
        text.Append("sample_count ").Append(result.Samples.Count.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("frames ").Append(frames.ToString(CultureInfo.InvariantCulture)).Append('\n');
        AppendSummary(text, summary);
        // The reduction the row's claim is made on, every figure as its own bits.
        // NaN is the pin's own "did not happen": a channel whose impact never came
        // would carry it, and the test that reads this channel says so rather than
        // reading a number.
        text.Append("collision impact_t=").Append(D(summary.ImpactT));
        text.Append(" arrival_speed=").Append(F(summary.ArrivalSpeed));
        text.Append(" leaving_speed=").Append(F(summary.LeavingSpeed));
        text.Append(" penetration=").Append(F(summary.Penetration));
        text.Append(" tunneled=").Append(summary.Tunneled.ToString(CultureInfo.InvariantCulture));
        text.Append(" crash_rise=").Append(F(summary.CrashRise));
        text.Append(" push_range_early=").Append(F(summary.PushRangeEarly));
        text.Append(" push_range_late=").Append(F(summary.PushRangeLate));
        text.Append(" push_penetration=").Append(F(summary.PushPenetration));
        text.Append('\n');
        // The two constants the reduction's windows are cut by, the pin's own
        // (Harness.cs 2077, 2080), so a reader does not have to take them on trust.
        text.Append("leaving_delay ").Append(D(Harness.LeavingDelay)).Append('\n');
        text.Append("contact_gap ").Append(F(Harness.ContactGap)).Append('\n');
        // The run's own tilt and height figures, on car.txt's names.
        text.Append("run peak_height=").Append(F(summary.PeakHeight));
        text.Append(" max_tilt=").Append(F(summary.MaxTilt));
        text.Append(" left_region_t=").Append(D(summary.LeftRegionT));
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
            // The pin's own two speed figures (Harness.cs 218, 220), which are
            // what the reduction's windows take the maximum of.
            text.Append(" speed=").Append(F(sample.Speed));
            text.Append(" touching=").Append(sample.Touching ? "1" : "0");
            text.Append(" awake_bodies=").Append(sample.Active.ToString(CultureInfo.InvariantCulture));
            text.Append(" height=").Append(F(sample.Height));
            text.Append(" ox=").Append(F(sample.Other.X));
            text.Append(" oy=").Append(F(sample.Other.Y));
            text.Append(" oz=").Append(F(sample.Other.Z));
            text.Append(" ovx=").Append(F(sample.OtherVelocity.X));
            text.Append(" ovy=").Append(F(sample.OtherVelocity.Y));
            text.Append(" ovz=").Append(F(sample.OtherVelocity.Z));
            text.Append(" oqx=").Append(F(sample.OtherRotation.X));
            text.Append(" oqy=").Append(F(sample.OtherRotation.Y));
            text.Append(" oqz=").Append(F(sample.OtherRotation.Z));
            text.Append(" oqw=").Append(F(sample.OtherRotation.W));
            text.Append(" ospeed=").Append(F(sample.OtherSpeed));
            text.Append('\n');
        }
        return text.ToString().Replace("\r\n", "\n");
    }

    /// <summary>The crash run's own words, read off the scene and the two actors
    /// the scenario's `Setup` placed, and the checks that tie them to the shipped
    /// [Jolt] section the harness loaded into that scene and to the mode the row
    /// requires. The reads mirror CarWatch.Read; this watch adds the run's own
    /// duration, hold, heartbeat, release and rest rule, and the second object.</summary>
    sealed class CrashWatch
    {
        public string Behaviour;
        public string Presets;
        public int VehicleType;
        public int CollisionSteps;
        public float GroundGravity;

        /// <summary>Whether `MaterialPins.Enabled` was set for this run, read off
        /// the harness's own static (MaterialPins.cs 27-31). The field is not
        /// named `MaterialPins` because that would shadow the class of the same
        /// name inside this scope.</summary>
        public bool Pinned;

        /// <summary>The run's own clock: `Duration` and `Hold` are what
        /// `Harness.Run` took from the options or the scenario's delegates, `Dt`
        /// is 1/RateHz, `ReleaseAt` is what `Setup` left and `StopAtRest` is
        /// whether the rest rule may end the run early (Harness.cs 428-430,
        /// 1843-1850). None of the four scenarios sets `StopAtRest`.</summary>
        public float Duration;
        public float Hold;
        public double Dt;
        public double ReleaseAt;
        public bool StopAtRest;

        public Vector3 Size;
        public Vector3 Position;
        public Quaternion Rotation;
        public float Density;
        public float Friction;
        public float Restitution;
        public float GravityModifier;
        public float Buoyancy;

        /// <summary>Whether the scenario placed a second object. crash-drop
        /// places none, and its gap is the terrain under it.</summary>
        public bool HasOther;
        public int OtherVehicleType = -1;
        public int OtherDriven;
        public Vector3 OtherSize;
        public Vector3 OtherPosition;
        public Quaternion OtherRotation;
        public bool OtherPhysical;
        public float OtherDensity;
        public float OtherFriction;
        public float OtherRestitution;
        public float OtherGravityModifier;
        public float OtherBuoyancy;

        /// <summary>Reads the run while it is live, after the scenario's own
        /// `Setup` has placed everything. `JoltScene.VehicleSettings` is what
        /// `JoltConfig.ToVehicleSettings` handed the controllers when the loaded
        /// section built it, `VehicleGroundGravityFactor` the section's own key
        /// carried to the controller, `CollisionSteps` the solver's count for the
        /// step rate the scene runs at, and the type code the `MakeVehicle` the
        /// scenario called put on the actor. The three scene members are
        /// `internal` to the module, and the actor's controller handle is an
        /// `internal` property over a private field, so those four are read
        /// by reflection, since the oracle's assembly is not on the module's
        /// `InternalsVisibleTo` list. The other harness recordings read the
        /// scene's own settings the same way. `VehicleSettings.Behaviour` and
        /// `Presets` are public and would not need it, but they reach this
        /// method as an `object`.</summary>
        public void Read(Run run)
        {
            if (run.PhysicsScene is not JoltScene scene)
                throw new InvalidOperationException("the crash run's scene was not Jolt");
            object settings = Member(scene, "VehicleSettings");
            Behaviour = ((VehicleBehaviour)Member(settings, "Behaviour")).ToString();
            Presets = ((VehiclePresetSet)Member(settings, "Presets")).ToString();
            CollisionSteps = (int)Member(scene, "CollisionSteps");
            GroundGravity = (float)Member(scene, "VehicleGroundGravityFactor");
            Pinned = MaterialPins.Enabled;
            PhysicsActor actor = run.Actor;
            if (actor == null)
                throw new InvalidOperationException("the crash scenario placed no actor");
            VehicleType = actor.VehicleType;
            VehicleController car = Member(actor, "VehicleControl") as VehicleController
                ?? throw new InvalidOperationException("the crash actor carries no vehicle controller");
            // The factor the controller actually holds, which the host assigned
            // from the scene's at registration. The two are the same number or
            // the run is not the stock one this channel records.
            if (car.GroundGravityFactor != GroundGravity)
                throw new InvalidOperationException(
                    "the scene's VehicleGroundGravityFactor is " + GroundGravity.ToString("R", CultureInfo.InvariantCulture)
                    + " and the controller holds " + car.GroundGravityFactor.ToString("R", CultureInfo.InvariantCulture));
            Duration = run.Duration;
            Hold = run.Hold;
            Dt = run.Dt;
            ReleaseAt = run.ReleaseAt;
            StopAtRest = run.StopAtRest;
            Size = run.ActorSize;
            Position = actor.Position;
            Rotation = actor.Orientation;
            Density = actor.Density;
            Friction = actor.Friction;
            Restitution = actor.Restitution;
            GravityModifier = actor.GravModifier;
            Buoyancy = actor.Buoyancy;
            HasOther = run.Other != null;
            OtherSize = run.OtherSize;
            OtherDriven = run.AlsoDriven.Count;
            if (!HasOther)
                return;
            PhysicsActor other = run.Other;
            OtherVehicleType = other.VehicleType;
            OtherPhysical = other.IsPhysical;
            OtherPosition = other.Position;
            OtherRotation = other.Orientation;
            OtherDensity = other.Density;
            OtherFriction = other.Friction;
            OtherRestitution = other.Restitution;
            OtherGravityModifier = other.GravModifier;
            OtherBuoyancy = other.Buoyancy;
        }

        /// <summary>Refuses to record when the run's words are not the stock mode
        /// the row requires, or not what the shipped section sets for itself.
        /// Every expectation below is the pin's own enum member, the pin's own
        /// compiled default or the section's own key, never a transcribed word.</summary>
        public void Confirm(IConfig shipped)
        {
            // The mode the row requires: the stock InWorldz behaviour and, under
            // it with `VehiclePresets` unset, the legacy preset values.
            RequireMode(Behaviour, VehicleBehaviour.InWorldz.ToString(), "the run's vehicle behaviour");
            RequireMode(Presets, VehiclePresetSet.Legacy.ToString(), "the run's effective presets");
            // The type code is the enum member every one of the four scenarios
            // names: `SetupCrashCar`'s own `MakeVehicle` for the wall, the box and
            // the head-on (Harness.cs 1807), the drop's own at 1579, and the
            // head-on's second car at 1562.
            int car = (int)HarnessVehicle.TYPE_CAR;
            if (VehicleType != car)
                throw new InvalidOperationException(
                    "the actor carries vehicle type " + VehicleType.ToString(CultureInfo.InvariantCulture)
                    + "; the scenarios make " + HarnessVehicle.TYPE_CAR);
            // The section's own spellings, where it sets one: `VehiclePresets`
            // overrides the behaviour's set where the section sets it.
            SameAsSection(shipped, "VehicleBehaviour", Behaviour);
            SameAsSection(shipped, "VehiclePresets", Presets);
            // The ground branch's factor, against the section's own key where it
            // sets one and against the compiled default where it does not.
            string key = shipped.Get("VehicleGroundGravityFactor");
            if (key == null)
            {
                if (GroundGravity != 1f)
                    throw new InvalidOperationException(
                        "the shipped [Jolt] section sets no VehicleGroundGravityFactor and the run used "
                        + GroundGravity.ToString("R", CultureInfo.InvariantCulture)
                        + "; the compiled default is 1");
            }
            else if (!float.TryParse(key.Trim(), NumberStyles.Float, CultureInfo.InvariantCulture, out float want)
                || want != GroundGravity)
            {
                throw new InvalidOperationException(
                    "the shipped [Jolt] section sets VehicleGroundGravityFactor = " + key.Trim()
                    + " and the run used " + GroundGravity.ToString("R", CultureInfo.InvariantCulture));
            }
            // The solver's steps at the rate the run took. `PhysicsStepRate` is
            // 0, so the section's own `CollisionSteps` is what the scene solves
            // with.
            string steps = shipped.Get("CollisionSteps");
            if (steps == null
                || !int.TryParse(steps.Trim(), NumberStyles.Integer, CultureInfo.InvariantCulture, out int count)
                || count != CollisionSteps)
            {
                throw new InvalidOperationException(
                    "the shipped [Jolt] section sets CollisionSteps " + (steps ?? "nothing")
                    + " and the run solved with " + CollisionSteps.ToString(CultureInfo.InvariantCulture));
            }
            // The four scenarios run on the module's shipped material defaults, as
            // the row's own cited test does (its Run helper sets no pin,
            // VehicleRestAndCrashTests.cs 20-26). The cited test's 11-versus-45
            // comparison pins them for its crash-headon arm (139-142); a pinned run
            // is a different recording and is refused rather than recorded under
            // these words.
            if (Pinned)
                throw new InvalidOperationException(
                    "the run's [Jolt] material keys were pinned; the four crash scenarios run on the shipped defaults");
        }

        static void RequireMode(string got, string want, string what)
        {
            if (!string.Equals(got, want, StringComparison.Ordinal))
                throw new InvalidOperationException(
                    what + " is " + got + "; row P3.85's crash channels require " + want);
        }

        /// <summary>A key the section leaves out takes the module's compiled
        /// default, which the run's own word already says; one it sets must spell
        /// what the run ended up with.</summary>
        static void SameAsSection(IConfig shipped, string key, string got)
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