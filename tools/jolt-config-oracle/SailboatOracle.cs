// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q197 (P3.77): the sailboat recording, in two arms that differ in one thing.
// Both run InWorldz's own VEHICLE_TYPE_SAILBOAT (10001, VehicleConstants.cs
// 94-95, whose own comment says Second Life has no such type) with the shipped
// presets at physics rate 0 - one physics step per 1/11 s heartbeat, six solver
// collision steps inside each - on the deterministic linux-x64 joltc the pin
// records (origin Rebuilt, joltc 886e0886, Jolt e77f1755), with the shipped
// [Jolt] section (VehicleBehaviour = InWorldz at RegionServerDefaults.ini 1503
// and the effective presets the InWorldz legacy set, JoltConfig.cs 305-308) and
// the injected VehicleClock (ClockEpoch 2000-01-01T00:00:00Z, Harness.cs 1872;
// only differences reach the controller).
//
// What the two arms differ in is the region's wind module, and that is the whole
// of the row's "with an injected wind sample and without one". `sailboat` gives
// the scene a module answering 10 m/s along +x at every cell, so the sailboat's
// own `REACT_TO_WIND` and `REACT_TO_CURRENTS` flags and its two wind efficiency
// vectors - the pair no other type in the legacy set carries nonzero
// (VehicleController.cs 3948-3949, against the boat's `Vector3.Zero` at 3990) -
// are the only horizontal thing acting on it, and its 24 s of motion is the
// wind's. `sailboat-calm` is the same run with the scene holding no wind module
// at all, which is the state every recording before this one ran in: nothing is
// read, nothing pushes, and the hull settles. `SailboatPair.Confirm` refuses to
// record two arms that differ in anything but the wind words, the scenario name
// and the run's own figures.
//
// # The wind seam, and why the module goes on by reflection
//
// The scene holds the region's wind module in `m_wind` (JoltScene.cs 109-111)
// and a region fills it when the region loads (580, `RequestModuleInterface`).
// The harness never loads a region - it calls `InitialiseWithoutScene`
// (Harness.cs 1876) - so the field is null and `TryGetWind` (120) answers false
// for every vehicle, however many wind flags it carries. The pin's own seam for
// that case is `JoltScene.UseWindModule` (113-114), whose comment names the
// tests and the harness as its two callers, and the pin's own host test uses it
// exactly this way (`VehicleWindHostTests.cs` 64-65). It is internal to the
// module and this assembly has no `InternalsVisibleTo` into it, so the call and
// the confirmation read of `WindModule` (123) both go by reflection.
//
// The module is a `DispatchProxy` over `IWindModule` rather than a class written
// out for the interface, for the reason the pin's own stand-in gives
// (`VehicleWindHostTests.cs` 24-25): `IWindModule` is an `INonSharedRegionModule`
// (IWindModule.cs 43), and a written-out implementor of one could be taken by a
// host's region-module discovery as one more module. The shape is the
// repository's own too (`tools/script-oracle/Sets/IwNotecardRemoteScript.cs`
// 447 and 1024-1029), top-level and public so the runtime-generated subclass
// `DispatchProxy.Create` derives is visible whatever the container's
// accessibility.
//
// It answers the same sample at every cell, takes no lock and allocates nothing.
// Both are required: `SampleWind` (JoltScene.cs 129-138) is called from inside
// the engine's collision steps, which the module's own comment says may run on a
// worker, and `SimulateWind` (VehicleController.cs 3011-3038) reads it there in
// every collision step ("sampled and applied in every collision step with the
// step's own length", 1223-1225). The pin's own stand-in logs the cells it was
// asked at in a `List<>` (VehicleWindHostTests.cs 28), which its single-threaded
// scene allows and this one does not: the counter is interlocked and the first
// cell is written once by the ask that wins the compare-exchange.
//
// A uniform module is the row's "injected wind sample", and it is not a weaker
// reading than it looks. The floor and the clamp the sample goes through
// (`SampleWind` 129-138: `MathF.Floor(Math.Clamp(...))` against a 1e6 limit) and
// the refusal on a position that is not finite are P3.23d's, already closed on
// the car in the file channel (`fixtures/jolt-file/vehicle-step/steps.txt`, the
// seven `wind-*` cases, each `op wind rig inworldz car`), and the pin's own host
// test reads them off the same seam. What this channel adds is the type the law
// was never run on: the sailboat is the only vehicle whose preset carries a
// nonzero wind efficiency, and the only one whose horizontal driver is the wind.
// `wind_cell_first` is what witnesses the position reaching the module here -
// the cell the first ask came at, which is the floor of where the hull started.
//
// # The scenario is the channel's own, and why
//
// The pin's harness has no sailboat scenario. That is measured rather than
// asserted: `Harness.Scenarios` (Harness.cs 906-1596) names no run of
// `VEHICLE_TYPE_SAILBOAT`, and across the pin's whole `Tests/` tree the type is
// made in one other place - the pin's own `VehicleWindTests.Sailboat`
// (VehicleWindTests.cs 44-50), which is a pure controller rig with no gravity,
// no hover, no terrain and no native body, and runs 90 steps of it. The row
// names no harness scenario either; its evidence cell names C# spans, where
// P3.20b through P3.23c name `boat`, `carturn`, `car`, `hover`, `airplane` and
// `balloon`. So, as the motorcycle channel does for its own type
// (MotorcycleOracle.cs 23-56), this one assembles the run from the pin's own
// public pieces: a `Scenario` with the pin's `Setup`, `World` and `Steady`
// delegates, the pin's own `Course`, the pin's own `Run.AddBox`, the pin's own
// `Run.MakeVehicle` and the pin's own controller, laws, presets and native Jolt.
// Nothing in the pinned checkout is modified. What the channel chooses for
// itself is the box, the place, the terrain level, the wind and the run's
// length, and every one of those is written into the file as data.
//
// The box, the place and the terrain level are the harness's own water arm - its
// `boat` scenario (Harness.cs 973-989: a 3 x 1.5 x 0.5 m box at (60, 128) half a
// metre over the water on a heightmap at 10 m, `Course.Water` 20 m being the
// water and `Course.Heightmap(0f, 10f)` the ground under it) - which is the only
// water arm the harness places and the sailboat is the type that arm's water was
// built for. The file carries the box as the actor kept it, read off the live
// run, not transcribed.
//
// # What the run measures
//
// The sailboat carries no motor, so nothing is held and nothing is released:
// `ReleaseAt` stays the harness's own NaN (Harness.cs 428), the summary's release
// figures stay NaN and `DistanceBeforeRelease` is the whole run's distance
// (2147), as they are in balloon.txt. There is no stop rule and no rest rule
// (430, 432), so the run carries every one of its 264 heartbeats whatever the
// hull does, and `Confirm` refuses a run that left the region or carried a
// sample the pin called non-finite.
//
// The wind's own law is a drag toward the wind, not a constant push: on each
// axis the wind acts until the vehicle is moving that way as fast as the wind
// does, then stops (`WindTaper`, HalcyonVehicleLaws.cs 131-139), and what is left
// is scaled by the efficiency and dropped under `VehicleLimits.MinPhysicsForce`
// (0.001, VehicleLimits.cs 85). At 10 m/s and 0.02 the push is 0.2 m/s per
// second, so the hull is still gaining at the end of 24 s and the run's last
// second is not a steady state - the steady window is the last second of the run
// because that is the window the summary's mean speed is over and the figures
// are comparable with balloon.txt's, and the row's envelope is read off the
// samples, not off that mean.
//
// The angular efficiency pitches the hull: the wind along the vehicle's x axis
// asks for a turn about y (HalcyonVehicleLaws.cs 122-129, "the vehicle heels away
// from the wind"), and the pin's own sailboat wind test says so - it discounts
// its 0.35 to 0.42 m/s band "for the bow the wind has lifted by then (the
// preset's angular efficiency pitches it)" (VehicleWindTests.cs 60-62). The `sail`
// line therefore carries the largest pitch and yaw rates alongside the largest
// tilt, so a run whose bow came up says so.
//
// The row's secondary case is `VehiclePresetDriveTests.SecondLife()` (line 47,
// `Tests/OpenSim.Region.PhysicsModules.Jolt.Scenarios.Vehicle.Tests/`), the
// documented presets at all four rates. It is not the mode this row proves and is
// not recorded here: this channel is the stock InWorldz recording, as car.txt,
// motorcycle.txt and balloon.txt are. Under Second Life's behaviour the wind law
// does not run at all (`SimulateWind` 3014 returns before it reads anything) and
// the preset's buoyancy is 1 rather than 0 (3957), so the two arms would not be
// two arms of one question.
//
// The effective parameter set is the whole of it: every `VehFloatParam` and
// every `VehVectorParam` in declaration order (VehicleProperties.cs 82-125), read
// off the live controller, as the motorcycle and sled channels carry theirs.
//
// # Where the row's cell lands at Pin9
//
// The row's source column names `VehicleController.cs` 482-483 and 3897-3936.
// The first is right: 482-483 is the `TYPE_SAILBOAT` arm of
// `ProcessTypeChangeCore` (471-508). The second lands on the *motorcycle's* case
// at this revision (3897-3934) and stops one line short of the sailboat's own
// (3936-3978), which is what this channel runs; `docs/found/Q197.md` records the
// discrepancy, as Q171's and Q166's record theirs.
//
// Two reads must match. The pinned checkout is not modified.

using System;
using System.Globalization;
using System.Linq;
using System.Reflection;
using System.Text;
using System.Threading;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.PhysicsModules.Jolt;
using OpenSim.Region.PhysicsModules.Jolt.Harness;
using OpenSim.Region.PhysicsModules.Jolt.Vehicles;
using OpenSim.Region.PhysicsModules.SharedBase;
// The enum `Harness.MakeVehicle` and `Harness.Run.AddBox` take (Harness.cs 639
// and 587). `OpenSim.Region.PhysicsModules.Jolt.Vehicles` declares a second,
// equal `Vehicle`, and this is the one the harness's own calls name.
using HarnessVehicle = OpenSim.Region.PhysicsModules.SharedBase.Vehicle;

namespace Ferroan.JoltConfigOracle;

static partial class RecordOracle
{
    /// <summary>Q197's sailboat channel, both arms, each read twice. The pair is
    /// checked against itself before it is handed back: the row closes on the
    /// preset with an injected wind sample and without one, so the two recordings
    /// must differ in the wind and in nothing else.</summary>
    internal static SailboatPair SailboatPairText()
    {
        SailboatArm wind = CaptureSailboat(true);
        if (!string.Equals(wind.Text, CaptureSailboat(true).Text, StringComparison.Ordinal))
            throw new InvalidOperationException("sailboat recording differed between two reads");
        SailboatArm calm = CaptureSailboat(false);
        if (!string.Equals(calm.Text, CaptureSailboat(false).Text, StringComparison.Ordinal))
            throw new InvalidOperationException("sailboat-calm recording differed between two reads");
        SailboatPair pair = new() { Wind = wind, Calm = calm };
        pair.Confirm();
        return pair;
    }

    // ---------------------------------------------------------------- the
    // channel's own inputs. Every one of them is written into the file, and
    // none of them is a transcription of a private harness constant.

    /// <summary>The box: the harness's own water arm's (Harness.cs 981), the
    /// only water vehicle box the harness places.</summary>
    static readonly Vector3 SailboatSize = new(3f, 1.5f, 0.5f);

    /// <summary>Where it starts and which way it faces: the harness's own water
    /// arm (`Harness.cs` 981) at (60, 128) with no rotation, half a metre over
    /// the water.</summary>
    const float SailboatX = 60f;
    const float SailboatY = 128f;
    const float SailboatLift = 0.5f;

    /// <summary>The terrain level under the water: the harness's own water arm's
    /// (`Harness.cs` 978, `Course.Heightmap(0f, 10f)`), so the course carries 10
    /// m of ground under `Course.Water`'s 20 m.</summary>
    const float SailboatTerrainLevel = 10f;

    /// <summary>The wind the injected module answers with: 10 m/s along +x, which
    /// is the figure the pin's own sailboat wind test blows (`VehicleWindTests.cs`
    /// 42, `Blowing(10f)`, over the sailboat at 56-64) and the direction the
    /// boat arm's heading faces, so the hull is pushed down its own nose.</summary>
    static readonly Vector3 SailboatWind = new(10f, 0f, 0f);

    /// <summary>The run's length in seconds. At 11 Hz that is 264 heartbeats, the
    /// motorcycle channel's own length, so the two channels' fixtures are the
    /// same size and their figures comparable.</summary>
    const double SailboatDuration = 24.0;

    /// <summary>The whole of `VehFloatParam`, in declaration order
    /// (VehicleProperties.cs 82-104).</summary>
    static (string Name, VehFloatParam Key)[] SailboatFloats =>
        Enum.GetValues<VehFloatParam>().Select(key => (key.ToString(), key)).ToArray();

    /// <summary>The whole of `VehVectorParam`, in declaration order
    /// (VehicleProperties.cs 111-125), which is where the sailboat's two wind
    /// efficiencies are declared (123-124).</summary>
    static (string Name, VehVectorParam Key)[] SailboatVecs =>
        Enum.GetValues<VehVectorParam>().Select(key => (key.ToString(), key)).ToArray();

    static SailboatArm CaptureSailboat(bool injected)
    {
        NativeIdentity native = RequireAnchor();
        string name = injected ? "sailboat" : "sailboat-calm";
        // The wind module the arm injects, or null for the calm arm, whose scene
        // is left holding none. Made here rather than inside `Setup` so the same
        // instance is what `Confirm` looks for on the scene.
        SailWindModule module = injected ? SailWindModule.Make(SailboatWind) : null;
        var watch = new SailboatWatch();
        // The scenario this channel assembles. `Harness.Run` takes Duration from
        // the options or the scenario's delegate (Harness.cs 1847-1848), so the
        // run's length is set here. There is no motor and no release: `Input` is
        // the harness's own empty delegate and `ReleaseAt` stays its NaN.
        var scenario = new Scenario
        {
            Name = name,
            Description = "InWorldz's VEHICLE_TYPE_SAILBOAT (10001) with the shipped presets on "
                + "10 m of water at (60, 128), no motor, over " + SailboatDuration.ToString("0.###", CultureInfo.InvariantCulture)
                + " s of heartbeats"
                + (injected
                    ? ", with a wind module injected into the scene answering 10 m/s along +x at every cell: "
                        + "the wind is the only horizontal thing acting on the hull."
                    : ", with no wind module in the scene: nothing is read and nothing pushes the hull."),
            Slopes = new[] { 0f },
            UsesSlope = false,
            DefaultDuration = _ => (float)SailboatDuration,
            DefaultHold = _ => 0f,
            World = _ => (Course.Heightmap(0f, SailboatTerrainLevel), Course.Water),
            Setup = run =>
            {
                // The module goes on before anything else: the scene exists by
                // now (Harness.cs 1869-1876 ran before `Setup`) and the first
                // step is after it, so every collision step of the run reads it.
                // A region would fill the field when it loaded (JoltScene.cs
                // 580); the harness loads no region, so this is the only way it
                // is filled.
                watch.Inject(run, module);
                run.AddBox(SailboatSize, new Vector3(SailboatX, SailboatY, Course.Water + SailboatLift), Quaternion.Identity);
                run.MakeVehicle(HarnessVehicle.TYPE_SAILBOAT);
                run.ApplyVehicleOverrides();
                watch.Read(run, module);
            },
            // The steady window is the last second of the run. The sailboat has
            // no motor to release and its forward friction timescale is 200 s
            // (VehicleController.cs 3939), so it is still gaining speed at the
            // end and no window is a steady state; this one is the window the
            // summary's mean speed is over, as balloon.txt's is.
            Steady = (_, sample) => sample.T > (float)SailboatDuration - 1.0 && sample.T <= (float)SailboatDuration,
        };
        // `ShippedConfig` is the harness's own default (Harness.cs 122) and this
        // recording's claim, so it is set here rather than left to the default:
        // the run starts from the [Jolt] section of RegionServerDefaults.ini,
        // which 1857-1859 copies into the config the scene loads.
        var options = new HarnessOptions { PhysicsRateHz = 0, ShippedConfig = true };
        RunResult result = Harness.Run(scenario, options);
        ConfirmLoaded(native);
        IConfig shipped = Harness.ShippedJolt();
        // The controller's own last wind sample, read off it once the run is over
        // and nothing steps any more. `WindSample` (VehicleController.cs 2992-2993)
        // is the pin's own accessor for it, "for tests".
        watch.ReadWindSample();
        watch.Confirm(shipped, result);

        double dt = 1.0 / options.RateHz;
        double duration = options.Duration ?? scenario.DefaultDuration(0f);
        (float[] heights, float water) = scenario.World(0f);
        var text = new StringBuilder();
        text.Append(FormatLine).Append('\n');
        text.Append("channel harness\n");
        text.Append("scenario ").Append(name).Append('\n');
        text.Append("baseline ").Append(Baseline).Append('\n');
        AppendSailboatSources(text);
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
        text.Append("hold ").Append(F((float)watch.Hold)).Append('\n');
        text.Append("key_repeat ").Append(F(options.KeyRepeat)).Append('\n');
        text.Append("release_at ").Append(F((float)watch.ReleaseAt)).Append('\n');
        text.Append("warm_up ").Append(options.WarmUpStep ? "1" : "0").Append('\n');
        text.Append("stop_at_rest ").Append(watch.StopAtRest ? "1" : "0").Append('\n');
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
        text.Append(string.Join(' ', SailboatFloats.Select(pair =>
            pair.Name + "=" + F(watch.Float(pair.Key)))));
        text.Append('\n');
        text.Append("vehicle_vecs ");
        text.Append(string.Join(' ', SailboatVecs.Select(pair =>
        {
            Vector3 v = watch.Vector(pair.Key);
            return pair.Name + "=" + F(v.X) + "-" + F(v.Y) + "-" + F(v.Z);
        })));
        text.Append('\n');
        text.Append("vehicle_flags ").Append(watch.Flags.ToString("X8", CultureInfo.InvariantCulture)).Append('\n');

        // The wind, as the run took it. `wind_speed` is what the module was told
        // to answer and `none` on the arm that injects no module; `wind_reads` is
        // how many times the controller asked for it; `wind_cell_first` is the
        // cell the first ask came at, which is where the hull was; `wind_sample`
        // is what the controller kept of the last ask, its own word for it
        // (VehicleController.cs 3021-3022 zeroes the z part whatever the module
        // answered).
        text.Append("wind_module ").Append(injected ? "injected" : "none").Append('\n');
        text.Append("wind_speed ");
        if (injected)
            text.Append(F(SailboatWind.X)).Append(' ').Append(F(SailboatWind.Y)).Append(' ').Append(F(SailboatWind.Z));
        else
            text.Append("none");
        text.Append('\n');
        text.Append("wind_reads ").Append(watch.WindReads.ToString(CultureInfo.InvariantCulture)).Append('\n');
        if (watch.HasFirstCell)
            text.Append("wind_cell_first ").Append(watch.FirstX.ToString(CultureInfo.InvariantCulture)).Append('-')
                .Append(watch.FirstY.ToString(CultureInfo.InvariantCulture)).Append('-')
                .Append(watch.FirstZ.ToString(CultureInfo.InvariantCulture)).Append('\n');
        else
            text.Append("wind_cell_first none\n");
        text.Append("wind_sample ").Append(F(watch.WindSample.X)).Append(' ').Append(F(watch.WindSample.Y))
            .Append(' ').Append(F(watch.WindSample.Z)).Append('\n');

        int frames = (int)Math.Ceiling(duration / dt - 1e-9);
        // The run carries every heartbeat of its 24 s: no stop rule is set, so a
        // run that stopped early would not be the row's window and is refused
        // here rather than recorded.
        if (result.Samples.Count != frames)
            throw new InvalidOperationException(
                name + " ran " + result.Samples.Count.ToString(CultureInfo.InvariantCulture)
                + " samples, not the scenario's " + frames.ToString(CultureInfo.InvariantCulture) + " heartbeats");
        if (result.Samples.Count == 0)
            throw new InvalidOperationException("the " + name + " run carried no samples");
        text.Append("sample_count ").Append(result.Samples.Count.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("frames ").Append(frames.ToString(CultureInfo.InvariantCulture)).Append('\n');
        AppendSummary(text, result.Summary);
        text.Append(SailLine(result, watch));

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
        var arm = new SailboatArm
        {
            Text = text.ToString().Replace("\r\n", "\n"),
            Summary = result.Summary,
            Injected = injected,
            WindReads = watch.WindReads,
            WindSample = watch.WindSample,
            RestSpeed = watch.RestSpeed,
            Frames = frames,
        };
        return arm;
    }

    /// <summary>The spans the row's own citations name at Pin9
    /// 41f18f983b, plus the spans this channel's run reaches. Every one was
    /// read at that revision; where the row's cell names a span that lands
    /// elsewhere here, the file names what is there instead, as
    /// `docs/found/Q197.md` records.</summary>
    static void AppendSailboatSources(StringBuilder text)
    {
        text.Append("source VehicleConstants.cs 94-98\n");
        text.Append("source VehicleController.cs 471-508\n");
        text.Append("source VehicleController.cs 482-483\n");
        text.Append("source VehicleController.cs 1223-1225\n");
        text.Append("source VehicleController.cs 1828-1831\n");
        text.Append("source VehicleController.cs 1883-1887\n");
        text.Append("source VehicleController.cs 2989-3038\n");
        text.Append("source VehicleController.cs 3936-3978\n");
        text.Append("source VehicleController.cs 3990\n");
        text.Append("source VehicleController.cs 4126\n");
        text.Append("source VehicleProperties.cs 82-125\n");
        text.Append("source VehicleProperties.cs 139-151\n");
        text.Append("source VehicleProperties.cs 157-184\n");
        text.Append("source VehicleSettings.cs 168-170\n");
        text.Append("source HalcyonVehicleLaws.cs 93-139\n");
        text.Append("source VehicleLimits.cs 85\n");
        text.Append("source JoltScene.cs 109-138\n");
        text.Append("source JoltScene.cs 580\n");
        text.Append("source VehicleStepProvider.cs 35 48 69-78 178\n");
        text.Append("source JoltVehicleBody.cs 30 142\n");
        text.Append("source IWindModule.cs 43-101\n");
        text.Append("source JoltConfig.cs 94 283 305-308 352 409-412\n");
        text.Append("source RegionServerDefaults.ini 1411 1503 1571\n");
        text.Append("source Harness.cs 385-411\n");
        text.Append("source Harness.cs 415-432\n");
        text.Append("source Harness.cs 586-603\n");
        text.Append("source Harness.cs 639-645\n");
        text.Append("source Harness.cs 736-745\n");
        text.Append("source Harness.cs 749-775\n");
        text.Append("source Harness.cs 973-989\n");
        text.Append("source Harness.cs 1817-1818\n");
        text.Append("source Harness.cs 1840-1953\n");
        text.Append("source Harness.cs 2094-2095\n");
        text.Append("source Harness.cs 2097-2170\n");
        text.Append("source VehicleWindHostTests.cs 24-88\n");
        text.Append("source VehicleWindTests.cs 42 44-64\n");
        text.Append("source VehiclePresetDriveTests.cs 43-51\n");
    }

    /// <summary>This channel's own figures, every one measured off the pin's
    /// samples. A sailboat has no motor and no release, so what the row measures
    /// is what the wind did to it: the peak speed and where it was, the speed and
    /// the height it ended at, the straight-line horizontal distance the run
    /// covered (`Harness.Horizontal`, 2094-2095, which is what the summary's
    /// `distance_before_release` is on an arm with no release), and the largest
    /// tilt, pitch rate and yaw rate - the pitch rate being the wind's angular
    /// efficiency lifting the bow, as the pin's own sailboat wind test notes
    /// (VehicleWindTests.cs 60-62).</summary>
    static string SailLine(RunResult result, SailboatWatch watch)
    {
        List<Sample> samples = result.Samples;
        float peak = float.NaN;
        double peakT = double.NaN;
        float maxTilt = 0f;
        float maxPitchRate = 0f;
        float maxYawRate = 0f;
        for (int i = 0; i < samples.Count; i++)
        {
            Sample s = samples[i];
            if (float.IsNaN(peak) || s.Speed > peak)
            {
                peak = s.Speed;
                peakT = s.T;
            }
            maxTilt = MathF.Max(maxTilt, s.Tilt);
            maxPitchRate = MathF.Max(maxPitchRate, MathF.Abs(s.AngularVelocity.Y));
            maxYawRate = MathF.Max(maxYawRate, MathF.Abs(s.AngularVelocity.Z));
        }
        Sample last = samples[^1];
        var text = new StringBuilder();
        text.Append("sail");
        text.Append(" peak_speed=").Append(F(peak));
        text.Append(" peak_t=").Append(SailboatR(peakT));
        text.Append(" end_speed=").Append(F(last.Speed));
        text.Append(" distance=").Append(F(MotorcycleHorizontal(samples[0].Position, last.Position)));
        text.Append(" max_tilt=").Append(F(maxTilt));
        text.Append(" max_pitch_rate=").Append(F(maxPitchRate));
        text.Append(" max_yaw_rate=").Append(F(maxYawRate));
        text.Append(" end_height=").Append(F(last.Height));
        text.Append(" end=").Append(F(last.Position.X)).Append(' ').Append(F(last.Position.Y)).Append(' ').Append(F(last.Position.Z));
        text.Append(" touching_at_end=").Append(last.Touching ? "1" : "0");
        text.Append(" awake_at_end=").Append(last.Active.ToString(CultureInfo.InvariantCulture));
        text.Append(" wind_module=").Append(watch.Injected ? "injected" : "none");
        text.Append('\n');
        return text.ToString();
    }

    /// <summary>A double figure the way the other recordings write one: the
    /// round-trip form, so NaN stays the word the replay parses.</summary>
    static string SailboatR(double value) => value.ToString("R", CultureInfo.InvariantCulture);

    /// <summary>One arm's recording and the figures the pair is checked against.</summary>
    internal sealed class SailboatArm
    {
        public string Text;
        public Summary Summary;
        public bool Injected;
        public long WindReads;
        public Vector3 WindSample;
        public float RestSpeed;
        public int Frames;
    }

    /// <summary>The two arms together, and the check that ties them: the row
    /// closes on the sailboat preset with an injected wind sample and without
    /// one, so the two recordings must differ in the wind and in nothing else the
    /// channel records.</summary>
    internal sealed class SailboatPair
    {
        public SailboatArm Wind;
        public SailboatArm Calm;

        /// <summary>The lines the two arms are allowed to differ in. Everything
        /// else - the native identity, the mode words, the section's own keys,
        /// the box as the actor kept it, the whole effective parameter set, the
        /// sample count - must be the same word in both, because the only thing
        /// the two runs were built to differ in is the wind.</summary>
        static readonly string[] SailArmWords =
        {
            "scenario", "wind_module", "wind_speed", "wind_reads", "wind_cell_first", "wind_sample",
            "summary", "sail",
        };

        public void Confirm()
        {
            if (!Wind.Injected || Calm.Injected)
                throw new InvalidOperationException("the sailboat pair is not one wind arm and one calm arm");
            // The seam ran, and ran only where it was given a module.
            if (Wind.WindReads <= 0)
                throw new InvalidOperationException("the wind arm's module was never asked for the wind");
            if (Calm.WindReads != 0)
                throw new InvalidOperationException(
                    "the calm arm's scene holds no wind module yet its controller asked "
                    + Calm.WindReads.ToString(CultureInfo.InvariantCulture) + " times for the wind");
            if (!SameBits(Calm.WindSample, Vector3.Zero))
                throw new InvalidOperationException(
                    "the calm arm's controller kept a wind sample of "
                    + Calm.WindSample.X.ToString("R", CultureInfo.InvariantCulture) + ", "
                    + Calm.WindSample.Y.ToString("R", CultureInfo.InvariantCulture) + ", "
                    + Calm.WindSample.Z.ToString("R", CultureInfo.InvariantCulture)
                    + "; with no module in the scene the controller zeroes it (VehicleController.cs 3016, 3021-3022)");
            // Both arms read the same live settings, so the rest speed the calm
            // arm's figure is judged against is the wind arm's too - and if the
            // two reads disagree, the recording is not two arms of one run.
            if (!SameBits(Wind.RestSpeed, Calm.RestSpeed))
                throw new InvalidOperationException(
                    "the two arms read different rest speeds (" + Wind.RestSpeed.ToString("R", CultureInfo.InvariantCulture)
                    + " and " + Calm.RestSpeed.ToString("R", CultureInfo.InvariantCulture) + ")");
            float rest = Calm.RestSpeed;
            if (rest <= 0f)
                throw new InvalidOperationException("the run's rest speed is " + rest.ToString("R", CultureInfo.InvariantCulture));
            // The row's claim, in the pin's own words for it: with a module in the
            // scene the hull is moving faster than the rest rule calls rest, and
            // without one it has come to rest. Both arms carry a steady window,
            // or neither figure means anything.
            if (float.IsNaN(Wind.Summary.SteadySpeed) || float.IsNaN(Calm.Summary.SteadySpeed))
                throw new InvalidOperationException("a sailboat arm's steady window carried no sample");
            if (!(Wind.Summary.SteadySpeed > rest))
                throw new InvalidOperationException(
                    "the wind arm's steady speed " + Wind.Summary.SteadySpeed.ToString("R", CultureInfo.InvariantCulture)
                    + " m/s is not above the run's own rest speed " + rest.ToString("R", CultureInfo.InvariantCulture));
            if (!(Calm.Summary.SteadySpeed <= rest))
                throw new InvalidOperationException(
                    "the calm arm's steady speed " + Calm.Summary.SteadySpeed.ToString("R", CultureInfo.InvariantCulture)
                    + " m/s is above the run's own rest speed " + rest.ToString("R", CultureInfo.InvariantCulture)
                    + "; the hull had not come to rest in the window");
            if (!(Wind.Summary.TopSpeed > Calm.Summary.TopSpeed))
                throw new InvalidOperationException("the wind arm never ran faster than the calm arm");
            if (!(Wind.Summary.DistanceBeforeRelease > Calm.Summary.DistanceBeforeRelease))
                throw new InvalidOperationException("the wind arm covered no further than the calm arm");
            // The two arms differ in the wind and in nothing else.
            string[] left = Wind.Text.Split('\n');
            string[] right = Calm.Text.Split('\n');
            if (left.Length != right.Length)
                throw new InvalidOperationException(
                    "the two sailboat arms recorded " + left.Length + " and " + right.Length + " lines");
            for (int i = 0; i < left.Length; i++)
            {
                if (string.Equals(left[i], right[i], StringComparison.Ordinal))
                    continue;
                string key = left[i].Split(' ')[0];
                if (key.StartsWith("i=", StringComparison.Ordinal))
                    continue;
                if (!SailArmWords.Contains(key, StringComparer.Ordinal))
                    throw new InvalidOperationException(
                        "line " + (i + 1).ToString(CultureInfo.InvariantCulture)
                        + " of the two sailboat arms differs and is not a wind word, the scenario name or the run's figures: "
                        + left[i]);
            }
        }

        static bool SameBits(Vector3 a, Vector3 b)
            => BitConverter.SingleToInt32Bits(a.X) == BitConverter.SingleToInt32Bits(b.X)
            && BitConverter.SingleToInt32Bits(a.Y) == BitConverter.SingleToInt32Bits(b.Y)
            && BitConverter.SingleToInt32Bits(a.Z) == BitConverter.SingleToInt32Bits(b.Z);

        static bool SameBits(float a, float b)
            => BitConverter.SingleToInt32Bits(a) == BitConverter.SingleToInt32Bits(b);
    }

    /// <summary>The run's own words, read off the scene, the actor and the
    /// controller its `Setup` left, the wind the arm gave the scene, and the
    /// checks that tie them to the shipped [Jolt] section the harness loaded into
    /// that scene and to the mode the row requires. Every expectation below is
    /// the pin's own enum member, const or the section's own key, never a
    /// transcribed word.</summary>
    sealed class SailboatWatch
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
        public float Hold;

        /// <summary>The settings' own rest speed (VehicleSettings.cs 168,
        /// `DefaultRestSpeed` at 170, the section's key at
        /// RegionServerDefaults.ini 1571 parsed at JoltConfig.cs 283 and handed
        /// over at 352): the threshold the pair's two arms are judged against,
        /// and the harness's own private 0.1 (Harness.cs 1817) by the same
        /// number.</summary>
        public float RestSpeed;

        /// <summary>The effective parameter set, as the controller answers it.</summary>
        public readonly Dictionary<VehFloatParam, float> FloatValues = new();
        public readonly Dictionary<VehVectorParam, Vector3> VecValues = new();
        public int Flags;

        // The wind, as this arm ran it.
        public bool Injected;
        public long WindReads;
        public bool HasFirstCell;
        public int FirstX;
        public int FirstY;
        public int FirstZ;
        public Vector3 WindSample;

        private VehicleController controller;
        private JoltScene scene;
        private SailWindModule module;

        public float Float(VehFloatParam key) => FloatValues[key];
        public Vector3 Vector(VehVectorParam key) => VecValues[key];

        /// <summary>Gives the live scene a wind module, or leaves it holding none.
        /// `UseWindModule` (JoltScene.cs 113-114) is internal to the module and
        /// this assembly has no `InternalsVisibleTo` into it, so the call is by
        /// reflection - the same reader the pin's own host test's caller needs
        /// none of, being inside the module's own assembly.</summary>
        public void Inject(Run run, SailWindModule wind)
        {
            if (run.PhysicsScene is not JoltScene scene)
                throw new InvalidOperationException("the sailboat run's scene was not Jolt");
            this.scene = scene;
            module = wind;
            Injected = wind != null;
            if (wind == null)
                return;
            MethodInfo method = typeof(JoltScene).GetMethod(
                "UseWindModule",
                BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (method == null)
                throw new InvalidOperationException("JoltScene has no UseWindModule to give the scene a wind module");
            method.Invoke(scene, new object[] { wind as IWindModule });
        }

        /// <summary>Reads the run while it is live, from the scene, the actor
        /// and the controller the scenario's `MakeVehicle` left. The scene words
        /// are internal to the module and the controller field is private to the
        /// actor, so they are read by reflection, as the other harness
        /// recordings read the scene's own settings.</summary>
        public void Read(Run run, SailWindModule wind)
        {
            if (scene == null)
                throw new InvalidOperationException("the sailboat run's scene was never given a wind module call");
            object settings = Member(scene, "VehicleSettings");
            Behaviour = ((VehicleBehaviour)Member(settings, "Behaviour")).ToString();
            Presets = ((VehiclePresetSet)Member(settings, "Presets")).ToString();
            CollisionSteps = (int)Member(scene, "CollisionSteps");
            object gravity = Member(scene, "DefaultGravity");
            GravityX = Component(gravity, "X");
            GravityY = Component(gravity, "Y");
            GravityZ = Component(gravity, "Z");
            RestSpeed = (float)Member(settings, "RestSpeed");
            // Which module the scene holds now, read here rather than after the
            // run: the harness disposes the scene with the result, and this is
            // the arm's own witness that the seam took.
            object held = MemberOrNull(scene, "WindModule");
            if (wind == null)
            {
                if (held != null)
                    throw new InvalidOperationException(
                        "the calm arm's scene holds a wind module; this channel gives it none");
            }
            else if (!ReferenceEquals(held, wind))
                throw new InvalidOperationException(
                    "the scene holds something other than the wind module this channel made");
            Hold = run.Hold;
            PhysicsActor actor = run.Actor;
            if (actor == null)
                throw new InvalidOperationException("the sailboat scenario placed no actor");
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
            controller = (VehicleController)Member(actor, "_vehicle");
            if (controller == null)
                throw new InvalidOperationException("the actor carries no vehicle controller");
            foreach ((string name, VehFloatParam key) in SailboatFloats)
                FloatValues[key] = controller.GetFloatParam(key);
            foreach ((string name, VehVectorParam key) in SailboatVecs)
                VecValues[key] = controller.GetVecParam(key);
            object props = Member(controller, "_props");
            Flags = (int)(ExtendedVehicleFlags)Member(props, "Flags");
        }

        /// <summary>The wind the module was asked for, once the run is over and
        /// nothing steps any more.</summary>
        public void ReadWindSample()
        {
            if (controller == null)
                throw new InvalidOperationException("the sailboat run has no controller");
            object sample = Member(controller, "WindSample");
            WindSample = sample is Vector3 vector
                ? vector
                : throw new InvalidOperationException("VehicleController.WindSample is not a Vector3");
            if (module == null)
                return;
            WindReads = module.Reads;
            HasFirstCell = module.HasFirstCell;
            FirstX = module.FirstX;
            FirstY = module.FirstY;
            FirstZ = module.FirstZ;
        }

        /// <summary>Refuses to record when the run's words are not the stock
        /// mode the row requires, not what the shipped section sets for itself,
        /// or not the sailboat this channel ran. Every expectation below is the
        /// pin's own enum member, const or the section's own key, never a
        /// transcribed word.</summary>
        public void Confirm(IConfig shipped, RunResult result)
        {
            // The mode the row requires: the stock InWorldz behaviour and, under
            // it with `VehiclePresets` unset, the legacy preset values
            // (JoltConfig.cs 305-308).
            Require(Behaviour, VehicleBehaviour.InWorldz.ToString(), "the run's vehicle behaviour");
            Require(Presets, VehiclePresetSet.Legacy.ToString(), "the run's effective presets");
            // The type code is the enum member the scenario's own `MakeVehicle`
            // call names, which is InWorldz's VEHICLE_TYPE_SAILBOAT
            // (VehicleConstants.cs 94-95).
            int sailboat = (int)HarnessVehicle.TYPE_SAILBOAT;
            if (VehicleType != sailboat)
                throw new InvalidOperationException(
                    "the actor carries vehicle type " + VehicleType.ToString(CultureInfo.InvariantCulture)
                    + "; the scenario makes " + HarnessVehicle.TYPE_SAILBOAT);
            Same(shipped, "VehicleBehaviour", Behaviour);
            Same(shipped, "VehiclePresets", Presets);
            Same(shipped, "VehicleRestSpeed", RestSpeed.ToString("R", CultureInfo.InvariantCulture));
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
            // This channel's own run: no stop rule, no release, every heartbeat
            // of the window carried, and the region never left.
            if (StopAtRest)
                throw new InvalidOperationException("the sailboat run set a stop-at-rest rule");
            if (!double.IsNaN(ReleaseAt))
                throw new InvalidOperationException(
                    "the sailboat run released at " + ReleaseAt.ToString("R", CultureInfo.InvariantCulture)
                    + " s; this channel holds no motor and sets no release");
            if (result.Samples.Count == 0)
                throw new InvalidOperationException("the sailboat run carried no samples");
            if (result.Summary.NonFinite != 0)
                throw new InvalidOperationException(
                    "the sailboat run carried " + result.Summary.NonFinite.ToString(CultureInfo.InvariantCulture)
                    + " samples the pin called non-finite");
            if (!double.IsNaN(result.Summary.LeftRegionT))
                throw new InvalidOperationException(
                    "the sailboat left the region at "
                    + result.Summary.LeftRegionT.ToString("R", CultureInfo.InvariantCulture) + " s");
            if (float.IsNaN(result.Summary.SteadySpeed))
                throw new InvalidOperationException("the sailboat's steady window carried no sample");
            // The box stands where this channel placed it, over the water.
            float placed = Course.Water + SailboatLift;
            if (MathF.Abs(Position.Z - placed) > 1e-4f)
                throw new InvalidOperationException(
                    "the box stands at " + Position.Z.ToString("R", CultureInfo.InvariantCulture)
                    + " m, not this channel's " + placed.ToString("R", CultureInfo.InvariantCulture)
                    + " m over the course's water");
            // The type's own flag word this channel's case depends on: the
            // preset's seven members combined (VehicleController.cs 3975-3977),
            // not the bits they hold. A sailboat that did not carry them is not
            // the preset the row closes on, and the two wind flags are what makes
            // the scene's module reach the controller at all (3013-3014).
            int flags = (int)(ExtendedVehicleFlags.NoDeflectionUp
                | ExtendedVehicleFlags.HoverWaterOnly
                | ExtendedVehicleFlags.LimitMotorUp
                | ExtendedVehicleFlags.LimitMotorDown
                | ExtendedVehicleFlags.ReactToWind
                | ExtendedVehicleFlags.ReactToCurrents
                | ExtendedVehicleFlags.TorqueWorldZ);
            if (Flags != flags)
                throw new InvalidOperationException(
                    "the sailboat's flag word is " + Flags.ToString("X8", CultureInfo.InvariantCulture)
                    + "; the InWorldz sailboat's presets give " + flags.ToString("X8", CultureInfo.InvariantCulture));
            // The two things that tell this type's preset from the boat's, both
            // read off the live controller and neither a transcribed number: the
            // preset gives the sailboat a linear wind efficiency where it gives
            // the boat none at all (3948 against 3990), and under InWorldz it
            // gives it no buoyancy (3957) so the hover alone holds it at the
            // surface - `HoverWaterOnly` (3975) makes the hover's base the water
            // level and its target that plus `HoverHeight` (2361-2364, 2379).
            // Both recordings leave the hull at the same height, 0.039976 m
            // below that target and inside the hover law's own butter zone of
            // `AT_HOVER_HEIGHT_TOLERANCE` 0.05 times the 0.8 efficiency
            // (`HalcyonVehicleLaws.cs` 516-517 and 538-539), which is why the
            // wind moves it along x and pitches it without lifting it.
            if (SameBits(Vector(VehVectorParam.LinearWindEfficiency), Vector3.Zero))
                throw new InvalidOperationException(
                    "the sailboat carries no linear wind efficiency; the boat's preset is the one that carries none");
            if (Buoyancy > 0f)
                throw new InvalidOperationException(
                    "the sailboat carries buoyancy " + Buoyancy.ToString("R", CultureInfo.InvariantCulture)
                    + "; under InWorldz the preset gives it 0 and the hover holds the hull (3957)");
            // The wind this arm ran: the module asked for, the cell it was asked
            // at, and what the controller kept of the last ask.
            if (Injected)
            {
                if (WindReads <= 0)
                    throw new InvalidOperationException("the scene holds a wind module and the controller never asked it");
                if (!HasFirstCell)
                    throw new InvalidOperationException("the wind module was asked and recorded no first cell");
                // The first ask is the floor of where the hull started: the box
                // was placed here and no step has run yet when `Setup` placed it.
                int x = (int)MathF.Floor(Position.X);
                int y = (int)MathF.Floor(Position.Y);
                int z = (int)MathF.Floor(Position.Z);
                if (FirstX != x || FirstY != y || FirstZ != z)
                    throw new InvalidOperationException(
                        "the wind module's first ask was at cell " + FirstX + "-" + FirstY + "-" + FirstZ
                        + "; the hull started at the floor of " + Position.X.ToString("R", CultureInfo.InvariantCulture)
                        + ", " + Position.Y.ToString("R", CultureInfo.InvariantCulture) + ", "
                        + Position.Z.ToString("R", CultureInfo.InvariantCulture));
                // What the controller kept is the module's sample with its z part
                // zeroed, which for a sample with no z part is the sample itself
                // (3021-3022).
                if (!SameBits(WindSample, new Vector3(SailboatWind.X, SailboatWind.Y, 0f)))
                    throw new InvalidOperationException(
                        "the controller's last wind sample is not the module's sample");
            }
            else
            {
                if (WindReads != 0)
                    throw new InvalidOperationException("the scene holds no wind module and the controller asked it "
                        + WindReads.ToString(CultureInfo.InvariantCulture) + " times");
                if (HasFirstCell)
                    throw new InvalidOperationException("the scene holds no wind module and a cell was still asked for");
                if (!SameBits(WindSample, Vector3.Zero))
                    throw new InvalidOperationException("the controller kept a wind sample with no module in the scene");
            }
        }

        static bool SameBits(Vector3 a, Vector3 b)
            => BitConverter.SingleToInt32Bits(a.X) == BitConverter.SingleToInt32Bits(b.X)
            && BitConverter.SingleToInt32Bits(a.Y) == BitConverter.SingleToInt32Bits(b.Y)
            && BitConverter.SingleToInt32Bits(a.Z) == BitConverter.SingleToInt32Bits(b.Z);

        static void Require(string got, string want, string what)
        {
            if (!string.Equals(got, want, StringComparison.Ordinal))
                throw new InvalidOperationException(
                    what + " is " + got + "; the row's sailboat channel requires " + want);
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

    /// <summary>`Member` for a name whose value may be null, which
    /// `RecordOracle.Member` refuses to hand back. The scene's `WindModule`
    /// (JoltScene.cs 123) is null on every arm but the wind one, and telling the
    /// two arms apart is the point.</summary>
    static object MemberOrNull(object target, string name)
    {
        const BindingFlags flags = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;
        Type type = target.GetType();
        PropertyInfo property = type.GetProperty(name, flags);
        if (property != null)
            return property.GetValue(target);
        FieldInfo field = type.GetField(name, flags) ?? throw new InvalidOperationException(name + " is missing");
        return field.GetValue(target);
    }
}

/// <summary>The wind module Q197's wind arm injects: the pin's own stand-in's
/// shape (`VehicleWindHostTests.cs` 26-44), a `DispatchProxy` over
/// `IWindModule` rather than a class written out for the interface, because
/// `IWindModule` is an `INonSharedRegionModule` (IWindModule.cs 43) and a
/// written-out implementor of one could be taken by a host's region-module
/// discovery as one more module. Top-level and public so the
/// runtime-generated subclass `DispatchProxy.Create` derives from it is visible
/// whatever this assembly's container types' accessibility, as
/// `tools/script-oracle/Sets/IwNotecardRemoteScript.cs` 1024-1029 records for
/// the same reason.
///
/// It answers the same sample at every cell, takes no lock and allocates
/// nothing, because `JoltScene.SampleWind` (129-138) is called from inside the
/// engine's collision steps, which may run on a worker, and
/// `VehicleController.SimulateWind` (3011-3038) reads it in every one of them.
/// Not sealed: `DispatchProxy.Create` generates a subclass of this type.</summary>
public class SailWindModule : DispatchProxy
{
    /// <summary>The sample every cell answers with.</summary>
    public Vector3 Speed;

    /// <summary>How many times `WindSpeed` was asked. Interlocked, not a list:
    /// the asks come from inside the engine's steps.</summary>
    private long m_reads;

    /// <summary>Whether the first ask's cell has been written, and the cell
    /// itself. The flag is taken with a compare-exchange, so exactly one ask
    /// writes the three fields and no two race on them.</summary>
    private int m_firstTaken;

    public int FirstX;
    public int FirstY;
    public int FirstZ;

    /// <summary>How many times `WindSpeed` was asked, read after the run is over.</summary>
    public long Reads => Interlocked.Read(ref m_reads);

    /// <summary>Whether any ask came at all.</summary>
    public bool HasFirstCell => Volatile.Read(ref m_firstTaken) != 0;

    /// <summary>Makes a module answering <paramref name="speed"/> at every cell.
    /// The cast is the pin's own (VehicleWindHostTests.cs 41-42):
    /// `Create` hands back the interface and the object behind it is this
    /// type's generated subclass.</summary>
    public static SailWindModule Make(Vector3 speed)
    {
        IWindModule module = Create<IWindModule, SailWindModule>();
        SailWindModule made = (SailWindModule)(object)module;
        made.Speed = speed;
        return made;
    }

    /// <summary>Every member but `WindSpeed` answers a default, as the pin's own
    /// stand-in does (VehicleWindHostTests.cs 32-33): the scene asks for the wind
    /// and for nothing else, and the region-module members are never reached
    /// because the module is handed to the scene directly rather than discovered
    /// by it.</summary>
    protected override object Invoke(MethodInfo method, object[] args)
    {
        if (method.Name != nameof(IWindModule.WindSpeed))
        {
            // The repository's own stand-in idiom - a default for a value type,
            // null for anything else - with the void guard this interface needs:
            // `IRegionModuleBase` has five void members and `typeof(void)` is a
            // value type, so the idiom on its own would throw from
            // `CreateInstance`. Nothing here reaches them; the scene asks for
            // the wind and for nothing else.
            if (method.ReturnType == typeof(void))
                return null;
            return method.ReturnType.IsValueType ? Activator.CreateInstance(method.ReturnType) : null;
        }
        int x = (int)args[0];
        int y = (int)args[1];
        int z = (int)args[2];
        Interlocked.Increment(ref m_reads);
        if (Interlocked.CompareExchange(ref m_firstTaken, 1, 0) == 0)
        {
            FirstX = x;
            FirstY = y;
            FirstZ = z;
        }
        return Speed;
    }
}