// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q171 (P3.24a): the motorcycle recording. It runs InWorldz's own
// VEHICLE_TYPE_MOTORCYCLE (10002, VehicleConstants.cs 95-98) with the shipped
// presets at physics rate 0 - one physics step per 1/11 s heartbeat, six solver
// collision steps inside each - on the deterministic linux-x64 joltc the pin
// records (origin Rebuilt, joltc 886e0886, Jolt e77f1755), with the shipped
// [Jolt] section (VehicleBehaviour = InWorldz at RegionServerDefaults.ini 1503
// and the effective presets the InWorldz legacy set, JoltConfig.cs 305-308) and
// the injected VehicleClock (ClockEpoch 2000-01-01T00:00:00Z, Harness.cs 1872;
// only differences reach the controller).
//
// This is the integrated channel the row's preset closes on: the motorcycle as
// its own case over time, not one short step. The run is 24 s of heartbeats and
// its motors are disabled and enabled twice inside it, which is what the row
// asks for and what one hold and one release cannot show - the forward key and
// the turn key are held for the first 6 s (the lean into a turn), both are
// released for the next 4 s, the forward key alone is held again for the next
// 8 s (the motors enabled a second time, straight), and both are released for
// the last 6 s while the machine is still at speed (the stop from speed).
//
// # The scenario is the channel's own, and why
//
// The pin's harness has no motorcycle scenario. That is measured here rather
// than asserted: `Harness.Scenarios` (Harness.cs 906-1596, the list plus the
// nine concatenated sets) names no run of `VEHICLE_TYPE_MOTORCYCLE`, every
// `MakeVehicle` call in the harness project passes TYPE_CAR, TYPE_SLED,
// TYPE_BOAT, TYPE_AIRPLANE or TYPE_BALLOON, and across the pin's whole `Tests/`
// tree the type is named in one file only - the pin's own vehicle scenario
// project, `VehicleRestoreLegacyPresetTests.cs`, over the four restore routes,
// where the question is what a saved record hands back and no motor is held at
// any point. The row cites no harness scenario either - its evidence cell names
// C# spans - where P3.20b through P3.23c name `boat`, `carturn`, `car`,
// `hover`, `airplane` and `balloon`. `Confirm` below refuses to record once
// the harness grows one of its own, so this channel cannot quietly keep
// running an assembly's scenario next to the pin's.
//
// So this oracle assembles the run from the pin's own public pieces, the way
// more than twenty other recorders here assemble a scenario of their own
// (`AngularTargetOracle.cs` 169, `AngularLockOracle.cs` 357 and 436,
// `GrabOracle.cs` 179, `HullFallbackOracle.cs` 164 and the rest): a `Scenario`
// with the pin's `Setup`, `Input` and `Steady` delegates, the pin's own
// `Course` ground, the pin's own `Run.AddBoxOnGround`, the pin's own
// `Run.MakeVehicle` and the pin's own `Run.SetVector`, over the pin's own
// controller, laws, presets and native Jolt. Nothing in the pinned checkout is
// modified. What the channel chooses for itself is the box, the place, the
// motor vectors and the schedule; every one of those is written into the file
// as data, so the replay issues the same calls and the recording says what it
// ran rather than leaving it to be read off this comment.
//
// The box, the place and the heading follow the harness's own level-ground car
// arm (`SetupCar`, Harness.cs 818-840: `AddBoxOnGround` at (165, 85) facing
// east, 2 cm over the course's ground). `CarSize` (802) is private to the
// harness, so the dimensions are this channel's own and not a transcription of
// it; the file carries the box as the actor kept it, read off the live run.
//
// # The motors
//
// `Run.HoldMotor` (Harness.cs 678-698) drives one hold: it re-sends the motor
// every `KeyRepeat` seconds until `Hold`, zeroes it once at `Hold` and sets
// `Released`, which no later call undoes. `Released` and `NextKey` are internal
// to the harness (433-434), so a second hold cannot re-arm it from another
// assembly. The channel therefore makes the same calls `HoldMotor` makes -
// `Run.SetVector` with `LINEAR_MOTOR_DIRECTION` and, when a turn key is held,
// `ANGULAR_MOTOR_DIRECTION` (Harness.cs 700-711), which is the path the
// simulator's script calls take through `SceneObjectPart` - on its own
// schedule, and records that schedule. The cadence is `HoldMotor`'s: the key
// goes down at the phase's first heartbeat and re-sends every `KeyRepeat`
// seconds after it, and the phase's last heartbeat sends the zero pair once,
// the angular zero only for a phase that held an angular motor, exactly as
// `HoldMotor`'s `angular.HasValue ? Vector3.Zero : null` does.
//
// The schedule is recorded twice over: as the phase table the run was built
// from (`motor_phases`, in heartbeats and as the vectors' bits), and as the
// per-heartbeat calls the driver derived from it (`motor_presses`,
// `motor_zeroes`, `motor_releases`, `motor_angular_zeroes`). The replay
// re-derives the lists from the recording's own `key_repeat` and phase table
// and asserts them equal, as the boat channel does for its own schedule, and
// the sample compare is what settles it: a call the pin did not make, or one it
// made and the replay did not, moves the trajectory and reddens the run.
//
// # What the run measures
//
// The row's envelope is the vehicle integrals channel's: at most 2 percent on
// steady linear speed and 3 percent on distance (`docs/plans/PHASE3-PHYSICS.md`
// section 3, the vehicle integrals row). The steady window is the last second
// of the turn hold, which is the fixed-duration steering case the envelope is
// written for, and the pin's own `Summary` carries it.
//
// The `drive` line is this channel's own figures, every one measured off the
// pin's samples: the peak speed and where it was, the largest tilt and the
// largest turn rate, the horizontal span of each of the run's four phases, the
// speed and the tilt at each release, the end speed, and the count of
// heartbeats whose controller reported its motors off by height. That last one
// is the row's other reading of "motors disabled": `SimulateMotorHeight`
// (VehicleController.cs 3050-3114) switches the motors off for a vehicle more
// than `VEHICLE_DISABLE_MOTORS_ABOVE` metres above what lies under it for
// `VEHICLE_DISABLE_MOTORS_AFTER` seconds, and the motorcycle preset carries 1.5
// and 2.5 (3928-3929), where the legacy car carries 0.75 (3887-3888). The word
// is read off the pin's own `VehicleController.MotorsOffByHeight` (3048) at
// every heartbeat, before the step, so a run that tripped it says so and a run
// that never did says so too.
//
// The effective parameter set is the whole of it: every `VehFloatParam` and
// every `VehVectorParam` in declaration order (VehicleProperties.cs 82-125),
// read off the live controller. The attract and balloon channels leave out the
// six InWorldz extensions those rows do not turn on; this row turns on two of
// them - `DisableMotorsAbove` and `DisableMotorsAfter` - and its lean is the
// banking trio, so a list with holes would not be the motorcycle's set.
//
// As for boat.txt, carturn.txt and balloon.txt, the mode words and the box are
// read off the run itself, not transcribed: `MotorcycleWatch.Read` takes them
// from the scene `Harness.Run` built and the actor its `Setup` placed while
// both are still live, and `MotorcycleWatch.Confirm` refuses to record when any
// of them is not the stock mode the row requires or not a word the shipped
// section sets for itself. `VehiclePresetDriveTests.SecondLife()` (line 47,
// `HarnessVehiclePins.cs` 21-26) is the row's secondary case and is not
// recorded here: this channel is the stock InWorldz recording.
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
// The enum `Harness.MakeVehicle` and `Harness.Run.SetVector` take (Harness.cs
// 639 and 654). `OpenSim.Region.PhysicsModules.Jolt.Vehicles` declares a
// second, equal `Vehicle`, and this is the one the harness's own calls name.
using HarnessVehicle = OpenSim.Region.PhysicsModules.SharedBase.Vehicle;

namespace Ferroan.JoltConfigOracle;

static partial class RecordOracle
{
    /// <summary>Q171's motorcycle channel, read twice.</summary>
    internal static string MotorcycleText()
    {
        string first = CaptureMotorcycle();
        string second = CaptureMotorcycle();
        if (!string.Equals(first, second, StringComparison.Ordinal))
            throw new InvalidOperationException("motorcycle recording differed between two reads");
        return first;
    }

    // ---------------------------------------------------------------- the
    // channel's own inputs. Every one of them is written into the file, and
    // none of them is a transcription of a private harness constant.

    /// <summary>The box: the harness's car box dimensions, which `CarSize`
    /// (Harness.cs 802) keeps private, so this channel carries its own.</summary>
    static readonly Vector3 MotorcycleSize = new(2f, 1f, 0.5f);

    /// <summary>Where it stands and which way it faces: the harness's own
    /// level-ground car arm, `SetupCar` (Harness.cs 821-826) at (165, 85)
    /// facing east with no rotation.</summary>
    const float MotorcycleX = 165f;
    const float MotorcycleY = 85f;

    /// <summary>The forward key and the turn key, the harness's own car motor
    /// and turn (`CarMotor` and `CarTurn`, Harness.cs 803-804, both private),
    /// which this channel carries as its own.</summary>
    static readonly Vector3 MotorcycleMotor = new(8f, 0f, 0f);
    static readonly Vector3 MotorcycleTurn = new(0f, 0f, 1f);

    /// <summary>The run's length in seconds. At 11 Hz that is 264 heartbeats.
    /// `Drive` sends the zero pair at `ToBeat`, so a phase's keys are down over
    /// `FromBeat` up to but not including `ToBeat`: beats 0-65 and 110-197, 154
    /// of them, and the other 110 of the 264 carry no key down. The recording's
    /// `motor_zeroes` and `motor_releases` are 66 and 198, and its 140 presses
    /// are those 154 beats less the 14 the re-send cadence skips.</summary>
    const double MotorcycleDuration = 24.0;

    /// <summary>The time the pin's summary measures its release figures from:
    /// the last heartbeat at which a motor is sent its zero.</summary>
    const double MotorcycleReleaseAt = 18.0;

    /// <summary>`SimulateBanking`'s own half pi (VehicleController.cs 2689),
    /// the scale the pin puts on the rise of the y axis before it divides by the
    /// banking range.</summary>
    const float BankHalfPi = (float)(Math.PI / 2.0);

    /// <summary>One held-key phase, in heartbeats: the key goes down at
    /// `FromBeat` and comes up at `ToBeat`. `Angular` null is a phase with no
    /// turn key, whose release then zeroes the linear motor alone, as
    /// `HoldMotor` does (`Harness.cs` 689).</summary>
    readonly record struct MotorPhase(int FromBeat, int ToBeat, Vector3 Linear, Vector3? Angular);

    static MotorPhase[] MotorcyclePhases() => new MotorPhase[]
    {
        new(0, 66, MotorcycleMotor, MotorcycleTurn),
        new(110, 198, MotorcycleMotor, null),
    };

    /// <summary>The whole of `VehFloatParam`, in declaration order
    /// (VehicleProperties.cs 82-104). The attract and balloon channels leave
    /// out the six InWorldz extensions; this row's preset sets
    /// `DisableMotorsAbove`, `DisableMotorsAfter`, `InvertedBankingModifier`,
    /// `MouselookAltitude`, `MouselookAzimuth` and `BankingAzimuth`, so its
    /// recording carries them.</summary>
    static (string Name, VehFloatParam Key)[] MotorcycleFloats =>
        Enum.GetValues<VehFloatParam>().Select(key => (key.ToString(), key)).ToArray();

    /// <summary>The whole of `VehVectorParam`, in declaration order
    /// (VehicleProperties.cs 111-125).</summary>
    static (string Name, VehVectorParam Key)[] MotorcycleVecs =>
        Enum.GetValues<VehVectorParam>().Select(key => (key.ToString(), key)).ToArray();

    static string CaptureMotorcycle()
    {
        NativeIdentity native = RequireAnchor();
        // The scenario this channel assembles. `Harness.Run` takes Duration from
        // the options or the scenario's delegate (Harness.cs 1847-1848), so the
        // run's length is set here and the harness's own single-hold schedule is
        // left unused: `Released` and `NextKey` stay where `Run` left them and
        // nothing reads them but `HoldMotor`.
        var watch = new MotorcycleWatch();
        var scenario = new Scenario
        {
            Name = "motorcycle",
            Description = "InWorldz's VEHICLE_TYPE_MOTORCYCLE (10002) with the shipped presets on "
                + "level ground facing east at (165, 85): the forward key <8,0,0> and the turn key "
                + "<0,0,1> held for 6 s, released for 4 s, the forward key alone held for 8 s, then "
                + "released for the last 6 s of the 24 s run. The pin's harness has no motorcycle "
                + "scenario, so MotorcycleOracle.cs assembles this one from the pin's own Scenario "
                + "and Run API.",
            Slopes = new[] { 0f },
            UsesSlope = false,
            DefaultDuration = _ => (float)MotorcycleDuration,
            DefaultHold = _ => 0f,
            World = _ => (Course.Heightmap(0f), Course.Water),
            Setup = run =>
            {
                // The harness's own level-ground car arm (Harness.cs 821-826,
                // 836-839) with the type the row is about: the box 2 cm over the
                // course's ground facing east, made the vehicle, the (empty)
                // override list applied, and the summary's release set to the
                // last motor release. No stop rule: the run carries every
                // heartbeat of its window whatever the machine does.
                run.AddBoxOnGround(MotorcycleSize, MotorcycleX, MotorcycleY, Quaternion.Identity);
                run.MakeVehicle(HarnessVehicle.TYPE_MOTORCYCLE);
                run.ApplyVehicleOverrides();
                run.ReleaseAt = MotorcycleReleaseAt;
                run.StopAtRest = false;
                watch.Read(run);
                watch.Arm(MotorcyclePhases(), run.Dt, run.Options.KeyRepeat);
            },
            Input = run =>
            {
                // The heartbeat's motor calls, then the read of the controller's
                // own motor state the `drive` line carries. `Input` runs before
                // the step (Harness.cs 1916-1918), so the state read is what the
                // last step left, as the car channel's ground-branch pair is.
                watch.Drive(run);
                watch.ReadMotorsOffByHeight();
            },
            // The steady window is the last second of the turn hold: the
            // fixed-duration steering case the vehicle integrals envelope is
            // written for (`DriveSteady`'s own shape, Harness.cs 849-852).
            Steady = (_, sample) => sample.T > 5.0 && sample.T <= 6.0,
        };
        // `ShippedConfig` is the harness's own default (Harness.cs 122) and this
        // recording's claim, so it is set here rather than left to the default:
        // the run starts from the [Jolt] section of RegionServerDefaults.ini,
        // which 1857-1859 copies into the config the scene loads.
        var options = new HarnessOptions { PhysicsRateHz = 0, ShippedConfig = true };
        RunResult result = Harness.Run(scenario, options);
        ConfirmLoaded(native);
        IConfig shipped = Harness.ShippedJolt();
        watch.Confirm(shipped, result);

        double dt = 1.0 / options.RateHz;
        double duration = options.Duration ?? scenario.DefaultDuration(0f);
        (float[] heights, float water) = scenario.World(0f);
        var text = new StringBuilder();
        text.Append(FormatLine).Append('\n');
        text.Append("channel harness\n");
        text.Append("scenario motorcycle\n");
        text.Append("baseline ").Append(Baseline).Append('\n');
        AppendMotorcycleSources(text);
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
        text.Append(string.Join(' ', MotorcycleFloats.Select(pair =>
            pair.Name + "=" + F(watch.Float(pair.Key)))));
        text.Append('\n');
        text.Append("vehicle_vecs ");
        text.Append(string.Join(' ', MotorcycleVecs.Select(pair =>
        {
            Vector3 v = watch.Vector(pair.Key);
            return pair.Name + "=" + F(v.X) + "-" + F(v.Y) + "-" + F(v.Z);
        })));
        text.Append('\n');
        text.Append("vehicle_flags ").Append(watch.Flags.ToString("X8", CultureInfo.InvariantCulture)).Append('\n');

        // The motor schedule, as the phase table the run was built from and as
        // the per-heartbeat calls the driver derived from it.
        text.Append("motor_phases ");
        text.Append(string.Join(' ', watch.Phases.Select(phase =>
            phase.FromBeat.ToString(CultureInfo.InvariantCulture) + "-" + phase.ToBeat.ToString(CultureInfo.InvariantCulture)
            + ":" + F(phase.Linear.X) + "-" + F(phase.Linear.Y) + "-" + F(phase.Linear.Z)
            + (phase.Angular.HasValue
                ? "-" + F(phase.Angular.Value.X) + "-" + F(phase.Angular.Value.Y) + "-" + F(phase.Angular.Value.Z)
                : "-none"))));
        text.Append('\n');
        text.Append("motor_presses ").Append(Beats(watch.PressBeats)).Append('\n');
        text.Append("motor_zeroes ").Append(Beats(watch.ZeroBeats)).Append('\n');
        text.Append("motor_releases ").Append(Beats(watch.ReleaseBeats)).Append('\n');
        text.Append("motor_angular_zeroes ").Append(Beats(watch.AngularZeroBeats)).Append('\n');
        text.Append("motor_heartbeats ").Append(watch.InputBeats.ToString(CultureInfo.InvariantCulture)).Append('\n');

        int frames = (int)Math.Ceiling(duration / dt - 1e-9);
        // The run carries every heartbeat of its 24 s: no stop rule is set, so a
        // run that stopped early would not be the row's window and is refused
        // here rather than recorded.
        if (result.Samples.Count != frames)
            throw new InvalidOperationException(
                "motorcycle ran " + result.Samples.Count.ToString(CultureInfo.InvariantCulture)
                + " samples, not the scenario's " + frames.ToString(CultureInfo.InvariantCulture) + " heartbeats");
        if (result.Samples.Count == 0)
            throw new InvalidOperationException("the motorcycle run carried no samples");
        text.Append("sample_count ").Append(result.Samples.Count.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("frames ").Append(frames.ToString(CultureInfo.InvariantCulture)).Append('\n');
        AppendSummary(text, result.Summary);
        text.Append(MotorcycleDriveLine(result, watch, frames));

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
    /// `docs/found/Q171.md` records.</summary>
    static void AppendMotorcycleSources(StringBuilder text)
    {
        text.Append("source VehicleConstants.cs 95-98\n");
        text.Append("source VehicleController.cs 401-409\n");
        text.Append("source VehicleController.cs 462-469\n");
        text.Append("source VehicleController.cs 471-508\n");
        text.Append("source VehicleController.cs 482-483\n");
        text.Append("source VehicleController.cs 2037-2052\n");
        text.Append("source VehicleController.cs 3044-3114\n");
        text.Append("source VehicleController.cs 3897-3935\n");
        text.Append("source VehicleController.cs 4114-4131\n");
        text.Append("source VehicleProperties.cs 82-125\n");
        text.Append("source VehicleProperties.cs 139-151\n");
        text.Append("source VehicleProperties.cs 157-184\n");
        text.Append("source HalcyonVehicleLaws.cs 313-330\n");
        text.Append("source JoltScene.cs 159\n");
        text.Append("source JoltScene.cs 498\n");
        text.Append("source JoltConfig.cs 305-308\n");
        text.Append("source JoltConfig.cs 409-412\n");
        text.Append("source RegionServerDefaults.ini 1411\n");
        text.Append("source RegionServerDefaults.ini 1503\n");
        text.Append("source Harness.cs 385-389\n");
        text.Append("source Harness.cs 598-603\n");
        text.Append("source Harness.cs 639-645\n");
        text.Append("source Harness.cs 654-674\n");
        text.Append("source Harness.cs 676-711\n");
        text.Append("source Harness.cs 736-745\n");
        text.Append("source Harness.cs 749-775\n");
        text.Append("source Harness.cs 818-840\n");
        text.Append("source Harness.cs 1840-1950\n");
        text.Append("source Harness.cs 2097-2170\n");
    }

    /// <summary>The beat lists as words. A driver makes at most one call per
    /// heartbeat, so a list is at most the run's own length and never grows
    /// without the run growing.</summary>
    static string Beats(List<int> beats) => beats.Count == 0
        ? "none"
        : string.Join(' ', beats.Select(beat => beat.ToString(CultureInfo.InvariantCulture)));

    /// <summary>This channel's own figures, every one measured off the pin's
    /// samples and the pin's own controller reads. The run's beats are cut into
    /// the phases the motor schedule leaves: the turn hold, the coast after it,
    /// the straight hold and the coast at speed after that. A span's distance is
    /// the pin's own straight-line horizontal measure (`Harness.Horizontal`,
    /// 2094-2095) between its first and last sample, which is what the summary's
    /// two distances are, and not a path length.</summary>
    static string MotorcycleDriveLine(RunResult result, MotorcycleWatch watch, int frames)
    {
        List<Sample> samples = result.Samples;
        // The cut points: the run's first beat, every phase's two ends and the
        // run's last, sorted and deduplicated, so a phase that starts where the
        // last one ends is not cut twice. The spans between them are the run's
        // holds and its coasts. Derived from the schedule, never a second
        // transcription of it.
        var cuts = new SortedSet<int> { 0, frames };
        foreach (MotorPhase phase in watch.Phases)
        {
            cuts.Add(phase.FromBeat);
            cuts.Add(phase.ToBeat);
        }
        if (cuts.Min > 0 || cuts.Max < samples.Count)
            throw new InvalidOperationException(
                "the motorcycle schedule's beats " + cuts.Min + " to " + cuts.Max
                + " do not cover the run's " + samples.Count + " heartbeats");
        int[] cut = cuts.ToArray();
        int spans = cut.Length - 1;

        float peak = float.NaN;
        double peakT = double.NaN;
        float maxTilt = 0f;
        float maxTurnRate = 0f;
        // The roll the pin's own banking measures, by the pin's own expression
        // (`SimulateBanking`, VehicleController.cs 2689-2696: the rise of the y
        // axis times pi/2 over the banking range, clamped to -1..1), and the
        // threshold it is compared against (`VehicleLimits.ThresholdBankAngle`,
        // read off the pin and not written down here). Under it the banking turn
        // motor asks for nothing, so the two words together say whether this
        // run's turn was a banked one or the angular motor's alone.
        float range = watch.Float(VehFloatParam.BankingAzimuth);
        float maxBankRoll = 0f;
        for (int i = 0; i < samples.Count; i++)
        {
            Sample s = samples[i];
            if (float.IsNaN(peak) || s.Speed > peak)
            {
                peak = s.Speed;
                peakT = s.T;
            }
            maxTilt = MathF.Max(maxTilt, s.Tilt);
            maxTurnRate = MathF.Max(maxTurnRate, MathF.Abs(s.AngularVelocity.Z));
            float roll = Utils.Clamp((Vector3.UnitY * s.Rotation).Z * BankHalfPi / range, -1f, 1f);
            maxBankRoll = MathF.Max(maxBankRoll, MathF.Abs(roll));
        }
        // Each span's own straight-line distance and the speed it ends at.
        var distance = new float[spans];
        var endSpeed = new float[spans];
        for (int span = 0; span < spans; span++)
        {
            Sample first = samples[cut[span]];
            Sample last = samples[Math.Min(cut[span + 1] - 1, samples.Count - 1)];
            distance[span] = MotorcycleHorizontal(first.Position, last.Position);
            endSpeed[span] = last.Speed;
        }
        // The state each release caught: the last sample before the heartbeat
        // that sent the zero, which is the machine's state as the key came up.
        float turnReleaseSpeed = float.NaN;
        float turnReleaseTilt = float.NaN;
        float straightReleaseSpeed = float.NaN;
        float straightReleaseTilt = float.NaN;
        if (watch.ReleaseBeats.Count > 0)
        {
            Sample before = samples[Math.Max(watch.ReleaseBeats[0] - 1, 0)];
            turnReleaseSpeed = before.Speed;
            turnReleaseTilt = before.Tilt;
        }
        if (watch.ReleaseBeats.Count > 1)
        {
            Sample before = samples[Math.Max(watch.ReleaseBeats[1] - 1, 0)];
            straightReleaseSpeed = before.Speed;
            straightReleaseTilt = before.Tilt;
        }
        var text = new StringBuilder();
        text.Append("drive");
        text.Append(" phases=").Append(watch.Phases.Length.ToString(CultureInfo.InvariantCulture));
        text.Append(" heartbeats=").Append(frames.ToString(CultureInfo.InvariantCulture));
        text.Append(" key_repeat=").Append(F(watch.KeyRepeat));
        text.Append(" peak_speed=").Append(F(peak));
        text.Append(" peak_t=").Append(MotorcycleR(peakT));
        text.Append(" max_tilt=").Append(F(maxTilt));
        text.Append(" max_turn_rate=").Append(F(maxTurnRate));
        text.Append(" max_bank_roll=").Append(F(maxBankRoll));
        text.Append(" bank_threshold=").Append(F(VehicleLimits.ThresholdBankAngle));
        text.Append(" banking_range=").Append(F(range));
        for (int span = 0; span < spans; span++)
        {
            text.Append(" span").Append(span.ToString(CultureInfo.InvariantCulture))
                .Append("_beats=").Append(cut[span].ToString(CultureInfo.InvariantCulture))
                .Append('-').Append(cut[span + 1].ToString(CultureInfo.InvariantCulture));
            text.Append(" span").Append(span.ToString(CultureInfo.InvariantCulture))
                .Append("_distance=").Append(F(distance[span]));
            text.Append(" span").Append(span.ToString(CultureInfo.InvariantCulture))
                .Append("_end_speed=").Append(F(endSpeed[span]));
        }
        text.Append(" turn_release_speed=").Append(F(turnReleaseSpeed));
        text.Append(" turn_release_tilt=").Append(F(turnReleaseTilt));
        text.Append(" straight_release_speed=").Append(F(straightReleaseSpeed));
        text.Append(" straight_release_tilt=").Append(F(straightReleaseTilt));
        text.Append(" end_speed=").Append(F(samples[^1].Speed));
        text.Append(" motors_off_by_height=").Append(watch.MotorsOffByHeight.Count.ToString(CultureInfo.InvariantCulture));
        text.Append(" motors_off_by_height_first=").Append(watch.MotorsOffByHeight.Count == 0
            ? MotorcycleR(double.NaN)
            : MotorcycleR(watch.MotorsOffByHeight[0] * watch.Dt));
        text.Append(" touching_at_end=").Append(samples[^1].Touching ? "1" : "0");
        text.Append('\n');
        return text.ToString();
    }

    /// <summary>The pin's own straight-line horizontal distance
    /// (`Harness.Horizontal`, 2094-2095).</summary>
    static float MotorcycleHorizontal(Vector3 a, Vector3 b)
        => MathF.Sqrt((a.X - b.X) * (a.X - b.X) + (a.Y - b.Y) * (a.Y - b.Y));

    /// <summary>A double figure the way the other recordings write one: the
    /// round-trip form, so NaN stays the word the replay parses.</summary>
    static string MotorcycleR(double value) => value.ToString("R", CultureInfo.InvariantCulture);

    /// <summary>The run's own words, read off the scene, the actor and the
    /// controller its `Setup` left, the motor schedule the channel drove, and
    /// the checks that tie them to the shipped [Jolt] section the harness loaded
    /// into that scene and to the mode the row requires.</summary>
    sealed class MotorcycleWatch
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

        // The motor schedule as it ran.
        public MotorPhase[] Phases = Array.Empty<MotorPhase>();
        public double Dt;
        public float KeyRepeat;
        public readonly List<int> PressBeats = new();
        public readonly List<int> ZeroBeats = new();
        public readonly List<int> ReleaseBeats = new();
        public readonly List<int> AngularZeroBeats = new();
        public int InputBeats;
        public readonly List<int> MotorsOffByHeight = new();

        private VehicleController controller;
        private int armed;
        private int phase = -1;
        private double nextKey;
        private bool down;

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
                throw new InvalidOperationException("the motorcycle run's scene was not Jolt");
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
                throw new InvalidOperationException("the motorcycle scenario placed no actor");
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
            foreach ((string name, VehFloatParam key) in MotorcycleFloats)
                FloatValues[key] = controller.GetFloatParam(key);
            foreach ((string name, VehVectorParam key) in MotorcycleVecs)
                VecValues[key] = controller.GetVecParam(key);
            object props = Member(controller, "_props");
            Flags = (int)(ExtendedVehicleFlags)Member(props, "Flags");
        }

        /// <summary>Arms the schedule. The driver is `HoldMotor`'s own cadence
        /// (`Harness.cs` 678-698) over more than one hold: the key goes down at
        /// the phase's first heartbeat and re-sends every `KeyRepeat` seconds
        /// after it, and the phase's last heartbeat sends the zero once.</summary>
        public void Arm(MotorPhase[] phases, double dt, float keyRepeat)
        {
            Phases = phases;
            Dt = dt;
            KeyRepeat = keyRepeat;
            // The phases must run forward and never overlap: a driver that sent
            // two schedules at one heartbeat would not be a schedule at all.
            for (int i = 0; i < phases.Length; i++)
            {
                if (phases[i].FromBeat >= phases[i].ToBeat)
                    throw new InvalidOperationException("motorcycle phase " + i + " does not run forward");
                if (i > 0 && phases[i].FromBeat <= phases[i - 1].ToBeat)
                    throw new InvalidOperationException(
                        "motorcycle phase " + i + " starts at or before phase " + (i - 1) + " ends");
            }
        }

        /// <summary>One heartbeat's motor calls, in the order `HoldMotor` makes
        /// them: the linear motor first and the angular motor with it
        /// (`Harness.cs` 700-711).</summary>
        public void Drive(Run run)
        {
            int beat = InputBeats;
            InputBeats++;
            // The phase boundaries are heartbeats, so they are compared with the
            // heartbeat; `HoldMotor`'s own re-send cadence is a time, so it is
            // compared with the time (`Harness.cs` 693-697).
            double now = beat * Dt;
            if (phase >= 0 && beat >= Phases[phase].ToBeat)
            {
                // The hold ends: the zero pair once, and no key until the next
                // phase's first heartbeat.
                run.SetVector(HarnessVehicle.LINEAR_MOTOR_DIRECTION, Vector3.Zero);
                ZeroBeats.Add(beat);
                if (Phases[phase].Angular.HasValue)
                {
                    run.SetVector(HarnessVehicle.ANGULAR_MOTOR_DIRECTION, Vector3.Zero);
                    AngularZeroBeats.Add(beat);
                }
                ReleaseBeats.Add(beat);
                down = false;
                phase = -1;
            }
            if (phase < 0 && armed < Phases.Length && beat >= Phases[armed].FromBeat)
            {
                phase = armed;
                armed++;
                nextKey = now + KeyRepeat;
                down = true;
                Press(run, beat);
                return;
            }
            if (phase >= 0 && down && now >= nextKey)
            {
                nextKey += KeyRepeat;
                Press(run, beat);
            }
        }

        private void Press(Run run, int beat)
        {
            run.SetVector(HarnessVehicle.LINEAR_MOTOR_DIRECTION, Phases[phase].Linear);
            PressBeats.Add(beat);
            if (Phases[phase].Angular.HasValue)
                run.SetVector(HarnessVehicle.ANGULAR_MOTOR_DIRECTION, Phases[phase].Angular.Value);
        }

        /// <summary>The controller's own motor state at this heartbeat, read
        /// before the step: whether the motor-height rule has the motors off.
        /// `MotorsOffByHeight` (VehicleController.cs 3048) is internal, so
        /// reflection is the reader.</summary>
        public void ReadMotorsOffByHeight()
        {
            if (controller == null)
                throw new InvalidOperationException("the motorcycle run has no controller");
            object off = Member(controller, "MotorsOffByHeight");
            if (off is not bool value)
                throw new InvalidOperationException("MotorsOffByHeight is not a bool");
            if (value)
                MotorsOffByHeight.Add(InputBeats - 1);
        }

        /// <summary>Refuses to record when the run's words are not the stock
        /// mode the row requires, not what the shipped section sets for itself,
        /// or not the run this channel describes. Every expectation below is the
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
            // call names, which is InWorldz's VEHICLE_TYPE_MOTORCYCLE
            // (VehicleConstants.cs 97-98).
            int motorcycle = (int)HarnessVehicle.TYPE_MOTORCYCLE;
            if (VehicleType != motorcycle)
                throw new InvalidOperationException(
                    "the actor carries vehicle type " + VehicleType.ToString(CultureInfo.InvariantCulture)
                    + "; the scenario makes " + HarnessVehicle.TYPE_MOTORCYCLE);
            Same(shipped, "VehicleBehaviour", Behaviour);
            Same(shipped, "VehiclePresets", Presets);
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
            // This channel's own run: no stop rule, every heartbeat of the
            // window carried, and the region never left.
            if (StopAtRest)
                throw new InvalidOperationException("the motorcycle run set a stop-at-rest rule");
            if (!BitConverter.DoubleToInt64Bits(ReleaseAt).Equals(BitConverter.DoubleToInt64Bits(MotorcycleReleaseAt)))
                throw new InvalidOperationException(
                    "the motorcycle run released at " + ReleaseAt.ToString("R", CultureInfo.InvariantCulture)
                    + " s; this channel sets " + MotorcycleReleaseAt.ToString("R", CultureInfo.InvariantCulture));
            if (result.Samples.Count != InputBeats)
                throw new InvalidOperationException(
                    "the run carried " + InputBeats.ToString(CultureInfo.InvariantCulture)
                    + " heartbeats of input and " + result.Samples.Count.ToString(CultureInfo.InvariantCulture)
                    + " samples");
            if (result.Samples.Count == 0)
                throw new InvalidOperationException("the motorcycle run carried no samples");
            if (!double.IsNaN(result.Summary.LeftRegionT))
                throw new InvalidOperationException(
                    "the motorcycle left the region at "
                    + result.Summary.LeftRegionT.ToString("R", CultureInfo.InvariantCulture) + " s");
            // The box stands where the harness's own `AddBoxOnGround` puts it
            // (Harness.cs 598-603), on the course's flat ground.
            float stand = Course.Ground + Size.Z * 0.5f + 0.02f;
            if (MathF.Abs(Position.Z - stand) > 1e-4f)
                throw new InvalidOperationException(
                    "the box stands at " + Position.Z.ToString("R", CultureInfo.InvariantCulture)
                    + " m, not AddBoxOnGround's " + stand.ToString("R", CultureInfo.InvariantCulture)
                    + " m on the course's ground");
            // The type's own preset words this channel's case depends on. The
            // flag word is the pin's own enum members combined, not the bits
            // they hold: a motorcycle that did not carry them is not the preset
            // the row closes on.
            int flags = (int)(ExtendedVehicleFlags.NoDeflectionUp
                | ExtendedVehicleFlags.HoverUpOnly
                | ExtendedVehicleFlags.LimitMotorUp
                | ExtendedVehicleFlags.LimitMotorDown
                | ExtendedVehicleFlags.LimitRollOnly
                | ExtendedVehicleFlags.TorqueWorldZ);
            if (Flags != flags)
                throw new InvalidOperationException(
                    "the motorcycle's flag word is " + Flags.ToString("X8", CultureInfo.InvariantCulture)
                    + "; the InWorldz motorcycle's presets give " + flags.ToString("X8", CultureInfo.InvariantCulture));
            // The motor-height rule the `drive` line reports on is live for this
            // type: its two keys are the preset's own positive pair, and neither
            // of the two ways `SimulateMotorHeight` (3070-3077) switches the
            // rule off - a hover timescale under the section's maximum, or
            // positive buoyancy - holds for it.
            float above = Float(VehFloatParam.DisableMotorsAbove);
            float after = Float(VehFloatParam.DisableMotorsAfter);
            if (above <= 0f || after <= 0f)
                throw new InvalidOperationException(
                    "the motorcycle's motor-height rule is off (above "
                    + above.ToString("R", CultureInfo.InvariantCulture) + ", after "
                    + after.ToString("R", CultureInfo.InvariantCulture) + ")");
            if (Float(VehFloatParam.HoverTimescale) < MaxHoverTimescale(shipped)
                || Float(VehFloatParam.Buoyancy) > 0f)
                throw new InvalidOperationException(
                    "the motorcycle's motor-height rule is switched off by its hover or its buoyancy");
            // The schedule this channel drove is the one the file records, and
            // the lists the driver derived agree with it.
            if (Phases.Length != 2)
                throw new InvalidOperationException("the motorcycle channel drove " + Phases.Length + " phases");
            if (Phases[0].Angular == null || Phases[1].Angular != null)
                throw new InvalidOperationException(
                    "the motorcycle channel's turn key is not held in the first phase alone");
            if (PressBeats.Count == 0 || ReleaseBeats.Count != 2 || ZeroBeats.Count != ReleaseBeats.Count)
                throw new InvalidOperationException(
                    "the motorcycle's motor schedule derived " + PressBeats.Count + " presses, "
                    + ZeroBeats.Count + " zeroes and " + ReleaseBeats.Count + " releases");
            if (AngularZeroBeats.Count != 1 || AngularZeroBeats[0] != ReleaseBeats[0])
                throw new InvalidOperationException("the motorcycle's angular zero is not the first phase's release");
            if (PressBeats[0] != 0)
                throw new InvalidOperationException("the motorcycle's first press is not the first heartbeat");
            if (ReleaseBeats[0] != Phases[0].ToBeat || ReleaseBeats[1] != Phases[1].ToBeat)
                throw new InvalidOperationException("the motorcycle's releases are not its phases' last heartbeats");
            foreach (int beat in PressBeats)
            {
                if (!Phases.Any(p => beat >= p.FromBeat && beat < p.ToBeat))
                    throw new InvalidOperationException(
                        "the motorcycle pressed its motor at heartbeat " + beat + ", outside every phase");
            }
            // The harness still has no motorcycle of its own. If it grows one,
            // this channel must run that one rather than an assembly's.
            Scenario found = Harness.Scenarios.FirstOrDefault(
                s => string.Equals(s.Name, "motorcycle", StringComparison.OrdinalIgnoreCase));
            if (found != null)
                throw new InvalidOperationException(
                    "the harness now has a scenario of its own named motorcycle; this channel must run that one");
        }

        /// <summary>The section's own `VehicleMaxHoverTimescale`, parsed the way
        /// the module parses it, which is the bound `SimulateMotorHeight` (3071)
        /// compares the hover timescale against.</summary>
        static float MaxHoverTimescale(IConfig shipped)
        {
            string raw = shipped.Get("VehicleMaxHoverTimescale");
            if (raw == null
                || !float.TryParse(raw.Trim(), NumberStyles.Float, CultureInfo.InvariantCulture, out float value))
                throw new InvalidOperationException(
                    "the shipped [Jolt] section sets no usable VehicleMaxHoverTimescale");
            return value;
        }

        static void Require(string got, string want, string what)
        {
            if (!string.Equals(got, want, StringComparison.Ordinal))
                throw new InvalidOperationException(
                    what + " is " + got + "; the row's motorcycle channel requires " + want);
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