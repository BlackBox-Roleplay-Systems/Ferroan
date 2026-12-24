// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q168 (P3.23b): the driver's camera (mouselook). This recorder runs the pin's own
// compiled harness on the three mouselook scenarios the row names - `mouselook-turn`
// (Harness.cs 1106-1118), `mouselook-hold` (1119-1131) and `mouselook-bank`
// (1132-1144) - plus a fourth run of `mouselook-hold` with the driver **out** of
// mouselook, and writes four recordings into fixtures/jolt-record: mouselook-turn.txt,
// mouselook-hold.txt, mouselook-hold-out.txt and mouselook-bank.txt. Physics rate 0 -
// one physics step per 1/11 s heartbeat, the section's own collision steps inside each -
// on the deterministic linux-x64 joltc the pin records (origin Rebuilt, joltc 886e0886,
// Jolt e77f1755), with the shipped [Jolt] section (VehicleBehaviour = InWorldz and the
// effective presets the InWorldz legacy set, JoltConfig.cs 305-308) and the injected
// VehicleClock.
//
// The row closes on "steer, hold and bank, with the camera above the dead zone and below
// it ... including the transition into mouselook steering and its release: one fixed
// vector proves neither". The four runs are those sentences on the harness's own camera
// and its own presets:
//
//   - mouselook-turn (steer above the zone, and its release): VEHICLE_TYPE_CAR on level
//     ground facing east with VEHICLE_FLAG_MOUSELOOK_STEER and the driver's camera at
//     Vector3.UnitY, 90 degrees left of the heading, in mouselook (Harness.cs
//     1113-1116). The yaw share saturates, so the law takes the whole of the script's
//     angular motor and the car turns left until it faces the camera and drives on
//     north. This channel runs the pin's own CI parameters for the scenario - `--hold 16
//     --duration 20` at Tests/JoltPhysicsHarness/ci/runs.txt 38, the `iw-mouselook-turn`
//     row - so the pin's committed baseline
//     Tests/JoltPhysicsHarness/ci/baselines/det-886e0886-linux-x64/iw-mouselook-turn.csv
//     witnesses this recording's own summary line: 220 steps at rate 11, a release at
//     16.000 s, top speed 7.923, 117.367 m before the release and 2.960 m after it. The
//     scenario's own defaults are a 6 s hold over a 15 s run (Harness.cs 1110), and the
//     channel says which it ran: `hold` and `duration` are the run's own words below.
//   - mouselook-hold (below the zone): the same car and flag with the camera at
//     Vector3.UnitX, along the car's own heading (Harness.cs 1126-1129). The yaw share
//     is 0 inside the dead zone - `VehicleLimits.ThresholdMouselookAngle`, pi/32
//     (VehicleLimits.cs 106), the floor a script's own set of either mouselook range is
//     clamped to (VehicleController.cs 562-567) - so the law sets no turn and the car
//     holds straight while the motor's grip runs down. The scenario's own hold is 1000 s
//     (Harness.cs 1123), longer than its 25 s run, so the motor is never released inside
//     the window and the run measures the hold; `release_at` and the summary's
//     `release_t` are then the run's own 1000 and `distance_after_release` the zero of a
//     run that never left its release point.
//   - mouselook-hold-out (the transition): `mouselook-hold` with the same fixed camera
//     vector and the driver **out** of mouselook, through the harness's own
//     `HarnessOptions.DriverInMouselook` (Harness.cs 50-52, whose own comment reads
//     "false gives the same camera with the driver out of mouselook"). The steer flag
//     then gates the law off (VehicleController.cs 3495-3498, where neither branch is
//     taken and the step returns), `ScriptMotorIgnored` is false (3538-3540) so the
//     script's own angular motor <0,0,1.5> does move the motor, and the car turns away
//     from the straight line mouselook-hold holds. Read against mouselook-hold the pair
//     isolates the one word that differs - `driver_in_mouselook` - the camera vector
//     being byte-identical in the two recordings, and that difference is the transition
//     into mouselook steering, which no single fixed vector shows.
//   - mouselook-bank (bank above the zone): VEHICLE_TYPE_AIRPLANE held up by buoyancy 1
//     60 m up facing east (SetupBankingAirplane, Harness.cs 1635-1643) with
//     VEHICLE_FLAG_MOUSELOOK_BANK and the camera 60 degrees right of east
//     (Harness.cs 1140). The yaw share is -1, so the bank branch rolls the airplane
//     toward the camera and banking turns it right (VehicleController.cs 3511-3512). The
//     scenario holds its motor for the whole run and `SetupBankingAirplane` sets no
//     `ReleaseAt`, so its summary carries no release at all - `release_t` NaN, which is
//     what the scenario measures.
//
// What the recording carries beside the pose, per the row's "record the measured
// numbers":
//
//   - the camera words: the world direction the harness fed and the mouselook state that
//     came with it, read back off the live actor through the pin's own
//     `TryGetCameraData` (PhysicsActor.cs 212-216) - the call `JoltPrim.DriverCameraAxis`
//     makes to hand the controller a `DriverView` (JoltPrim.cs 2545, the assignment at
//     2533) - rather than transcribed from the scenario's call, together with the
//     harness's camera-noise settings. `Confirm` refuses any run whose noise is not 0:
//     the shaking camera (Harness.cs 53-57 and the branch at 1650-1688) is the pin's CI
//     measurement of whether the steering hunts, it is seeded and re-drawn at every
//     camera update, and a recording of it would not be reproducible from a fixture. The
//     transition and the release this row names are the mouselook state and the motor's
//     release instead.
//   - the exact corrective commands: every documented float and vector param and the
//     engine's flag word, read off the live controller the scenario's type call left
//     behind (`MouselookWatch.Read`), the route `AttractOracle.cs` and `AirplaneOracle.cs`
//     take. The six InWorldz floats after the documented thirteen are on this line where
//     Q167's airplane line leaves them off, and the reason is this row: the mouselook
//     pair is the range the dead zone is measured against, `BankingAzimuth` and
//     `InvertedBankingModifier` scale the bank run's roll, and the motor-height pair is
//     switched off by the bank run's buoyancy 1 but is still the effective set the
//     controller holds and the replay compares word for word.
//   - the motor schedule `HoldMotor` derives for this run (Harness.cs 678-697): the
//     heartbeats the keys are sent on and the heartbeat they are zeroed on, which is the
//     release, and the replay feeds the same heartbeats.
//   - the run's own motors and the angular motor direction the motor works on at the
//     second heartbeat: `LinearMotorDirection` and `AngularMotorDirection` as the
//     controller stores them, whether an angular motor is held at all, and
//     `AngularMotorDirectionInEffect` (VehicleController.cs 1601, the controller's
//     `_props.Dynamics.AngularDirection`) - the controller's own output of the camera's
//     share, which is the law's answer to the camera and the word a fixed vector cannot
//     give. On the hold run it is the zero the preset left: the share is inside the dead
//     zone so the law sets nothing, and `ScriptMotorIgnored` keeps the script's own set
//     from moving the motor either. On the turn and bank runs it is the share times the
//     script's direction - <0,0,1.5> where the yaw share saturates at +1 and the steer
//     branch takes `xcam * direction.Z`, and <0.5,0,0> where the bank branch takes
//     `-xcam * direction.X` at a share of -1.
//
// As for the other channels, the mode words and the box are read off the run itself, not
// transcribed: `MouselookWatch.Read` takes them from the scene `Harness.Run` built and
// the actor its `Setup` placed while both are still live, and `MouselookWatch.Confirm`
// refuses to record when any of them is not the stock mode the row requires, not a word
// the shipped section sets for itself, not the run this channel asks for, or not a camera
// and a motor the law can read.
//
// Two reads must match. The pinned checkout is not modified.

using System.Globalization;
using System.Reflection;
using System.Text;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Region.PhysicsModules.Jolt;
using OpenSim.Region.PhysicsModules.Jolt.Harness;
using OpenSim.Region.PhysicsModules.Jolt.Vehicles;
using OpenSim.Region.PhysicsModules.SharedBase;
// The enum `Harness.MakeVehicle` and the param codes `Run.SetFloat` take
// (Harness.cs 639, 647, and the scenarios' calls at 1113, 1126 and 1139).
// `OpenSim.Region.PhysicsModules.Jolt.Vehicles` declares a second, equal
// `Vehicle`, and this is the one the harness's own scenario names.
using HarnessVehicle = OpenSim.Region.PhysicsModules.SharedBase.Vehicle;

namespace Ferroan.JoltConfigOracle;

static partial class RecordOracle
{
    /// <summary>The four mouselook runs this row's channel records. Each is one of the
    /// pin's own harness scenarios, or - <see cref="MouselookChannel.HoldOut"/> - the
    /// same scenario with the driver out of mouselook, which is the transition the row
    /// names and which no scenario of its own carries.</summary>
    internal enum MouselookChannel
    {
        Turn,
        Hold,
        HoldOut,
        Bank,
    }

    /// <summary>Q168's mouselook channels: four runs, each read twice.</summary>
    internal static string MouselookTurnText() => ReadMouselookTwice(MouselookChannel.Turn);
    internal static string MouselookHoldText() => ReadMouselookTwice(MouselookChannel.Hold);
    internal static string MouselookHoldOutText() => ReadMouselookTwice(MouselookChannel.HoldOut);
    internal static string MouselookBankText() => ReadMouselookTwice(MouselookChannel.Bank);

    static string ReadMouselookTwice(MouselookChannel channel)
    {
        string name = ChannelName(channel);
        string first = CaptureMouselook(channel);
        string second = CaptureMouselook(channel);
        if (!string.Equals(first, second, StringComparison.Ordinal))
            throw new InvalidOperationException(name + " recording differed between two reads");
        return first;
    }

    /// <summary>The fixture's own file name for a channel, which is also the name the
    /// recording carries on its `scenario` line and the manifest's entry for it.</summary>
    static string ChannelName(MouselookChannel channel) => channel switch
    {
        MouselookChannel.Turn => "mouselook-turn",
        MouselookChannel.Hold => "mouselook-hold",
        MouselookChannel.HoldOut => "mouselook-hold-out",
        MouselookChannel.Bank => "mouselook-bank",
        _ => throw new InvalidOperationException("unknown mouselook channel"),
    };

    /// <summary>The harness scenario each channel runs. `HoldOut` runs the harness's own
    /// `mouselook-hold` with <see cref="HarnessOptions.DriverInMouselook"/> false; the
    /// other three run their own scenario.</summary>
    static string MouselookScenarioName(MouselookChannel channel) => channel switch
    {
        MouselookChannel.Turn => "mouselook-turn",
        MouselookChannel.Hold or MouselookChannel.HoldOut => "mouselook-hold",
        MouselookChannel.Bank => "mouselook-bank",
        _ => throw new InvalidOperationException("unknown mouselook channel"),
    };

    /// <summary>The turn run's hold and duration: the pin's own CI row for this scenario
    /// (`Tests/JoltPhysicsHarness/ci/runs.txt` 38, `--rate 11 --physics-rate 0,45 --hold
    /// 16 --duration 20 --jolt VehicleBehaviour=InWorldz`), which is what makes the pin's
    /// committed baseline `ci/baselines/det-886e0886-linux-x64/iw-mouselook-turn.csv` a
    /// witness of this recording's summary. The scenario's own defaults are a 6 s hold
    /// over a 15 s run (Harness.cs 1110). The rate is the harness's own 11 (Harness.cs
    /// 38) and the physics rate is the 0 the family's channels run at.</summary>
    const float TurnHold = 16f;
    const float TurnDuration = 20f;

    /// <summary>The documented float params in the order `VehicleProperties.cs` 83-104
    /// declares them - the block the row cites - and the six InWorldz floats after them.
    /// Q167's airplane line stops at the thirteen because that run reaches none of the six
    /// with an effect; this row's runs do: the mouselook pair is the range the dead zone
    /// is measured against (`VehicleController.cs` 562-567 clamps a script's own set of
    /// either to [`VehicleLimits.ThresholdMouselookAngle`, pi]), the banking pair scales
    /// the bank run's roll, and the motor-height pair is switched off by the bank run's
    /// buoyancy 1 but is still the effective set the controller holds and the replay
    /// compares. All six are therefore recorded, and `Confirm` holds the mouselook pair to
    /// the clamp it is clamped by.</summary>
    static readonly (string Name, VehFloatParam Key)[] MouselookFloats =
    {
        ("AngularDeflectionEfficiency", VehFloatParam.AngularDeflectionEfficiency),
        ("AngularDeflectionTimescale", VehFloatParam.AngularDeflectionTimescale),
        ("BankingEfficiency", VehFloatParam.BankingEfficiency),
        ("BankingMix", VehFloatParam.BankingMix),
        ("BankingTimescale", VehFloatParam.BankingTimescale),
        ("Buoyancy", VehFloatParam.Buoyancy),
        ("HoverEfficiency", VehFloatParam.HoverEfficiency),
        ("HoverHeight", VehFloatParam.HoverHeight),
        ("HoverTimescale", VehFloatParam.HoverTimescale),
        ("LinearDeflectionEfficiency", VehFloatParam.LinearDeflectionEfficiency),
        ("LinearDeflectionTimescale", VehFloatParam.LinearDeflectionTimescale),
        ("VerticalAttractionEfficiency", VehFloatParam.VerticalAttractionEfficiency),
        ("VerticalAttractionTimescale", VehFloatParam.VerticalAttractionTimescale),
        ("InvertedBankingModifier", VehFloatParam.InvertedBankingModifier),
        ("MouselookAltitude", VehFloatParam.MouselookAltitude),
        ("MouselookAzimuth", VehFloatParam.MouselookAzimuth),
        ("BankingAzimuth", VehFloatParam.BankingAzimuth),
        ("DisableMotorsAbove", VehFloatParam.DisableMotorsAbove),
        ("DisableMotorsAfter", VehFloatParam.DisableMotorsAfter),
    };

    /// <summary>The vector params in the order `VehicleProperties.cs` 111-125 declares
    /// them, directions included: the motor direction the scenario sends lands on
    /// `LinearMotorDirection` during the run, and the recorded word at Setup is what the
    /// preset left, which is part of the effective set the replay holds.</summary>
    static readonly (string Name, VehVectorParam Key)[] MouselookVecs =
    {
        ("LinearFrictionTimescale", VehVectorParam.LinearFrictionTimescale),
        ("AngularFrictionTimescale", VehVectorParam.AngularFrictionTimescale),
        ("LinearMotorDirection", VehVectorParam.LinearMotorDirection),
        ("AngularMotorDirection", VehVectorParam.AngularMotorDirection),
        ("LinearMotorOffset", VehVectorParam.LinearMotorOffset),
        ("LinearMotorTimescale", VehVectorParam.LinearMotorTimescale),
        ("AngularMotorTimescale", VehVectorParam.AngularMotorTimescale),
        ("LinearMotorDecayTimescale", VehVectorParam.LinearMotorDecayTimescale),
        ("AngularMotorDecayTimescale", VehVectorParam.AngularMotorDecayTimescale),
        ("LinearWindEfficiency", VehVectorParam.LinearWindEfficiency),
        ("AngularWindEfficiency", VehVectorParam.AngularWindEfficiency),
    };

    static string CaptureMouselook(MouselookChannel channel)
    {
        string name = ChannelName(channel);
        NativeIdentity native = RequireAnchor();
        Scenario source = Harness.Find(MouselookScenarioName(channel));
        if (source == null)
            throw new InvalidOperationException("the harness has no " + MouselookScenarioName(channel) + " scenario");

        // `ShippedConfig` is the harness's own default (Harness.cs 122) and this
        // recording's claim, so it is set here rather than left to the default: the run
        // starts from the [Jolt] section of RegionServerDefaults.ini, which 1857-1859
        // copies into the config the scene loads. `DriverInMouselook` is the transition:
        // every channel but `HoldOut` puts the driver in mouselook (Harness.cs 50-52),
        // and `Harness.Run` hands it to `DriverCamera`, which puts it in the CameraData it
        // subscribes (1684 and 1693). `Hold` and `Duration` are the turn channel's own,
        // the pin's CI parameters; the other three take their scenario's (`Harness.Run`
        // reads the options first and the scenario's delegates second, 1847-1848). The
        // camera noise stays at the harness's 0 and `Confirm` refuses any other: a seeded,
        // time-dependent camera is not reproducible from a fixture.
        var options = new HarnessOptions
        {
            PhysicsRateHz = 0,
            ShippedConfig = true,
            DriverInMouselook = channel != MouselookChannel.HoldOut,
            Hold = channel == MouselookChannel.Turn ? TurnHold : null,
            Duration = channel == MouselookChannel.Turn ? TurnDuration : null,
        };

        // The run's own words, read while it is live. `Harness.Run` hands back only the
        // result and disposes the scene with it, so the reads hang off the scenario's own
        // delegates: `Setup` places the box, its vehicle and its camera, and then the
        // scene, the actor, the camera and the controller's effective parameters are read
        // while both are still live; `Input` runs before every heartbeat and reads the
        // motors at the second one. `Find` returns the harness list's own scenario, so
        // both delegates go back in the `finally` and the list is left as found - for the
        // second read below and for every other channel this oracle writes.
        var watch = new MouselookWatch(channel, name);
        Action<Run> scenarioSetup = source.Setup;
        Action<Run> scenarioInput = source.Input;
        RunResult result;
        try
        {
            source.Setup = run =>
            {
                scenarioSetup(run);
                watch.Read(run);
            };
            source.Input = run =>
            {
                scenarioInput(run);
                watch.ReadMotor(run);
            };
            result = Harness.Run(source, options);
        }
        finally
        {
            source.Setup = scenarioSetup;
            source.Input = scenarioInput;
        }
        ConfirmLoaded(native);
        IConfig shipped = Harness.ShippedJolt();
        watch.Confirm(shipped);

        // The run's own constants: Harness.Run takes Duration and Hold from the options
        // or the scenario's delegates (Harness.cs 1847-1848).
        double dt = 1.0 / options.RateHz;
        double duration = options.Duration ?? source.DefaultDuration(0f);
        double hold = options.Hold ?? source.DefaultHold(0f);
        (float[] heights, float water) = source.World(0f);
        var text = new StringBuilder();
        text.Append(FormatLine).Append('\n');
        text.Append("channel harness\n");
        text.Append("scenario ").Append(name).Append('\n');
        text.Append("harness_scenario ").Append(MouselookScenarioName(channel)).Append('\n');
        text.Append("baseline ").Append(Baseline).Append('\n');
        text.Append("source VehicleController.cs 562-569\n");
        text.Append("source VehicleController.cs 1057-1059\n");
        text.Append("source VehicleController.cs 1595-1605\n");
        text.Append("source VehicleController.cs 3415-3460\n");
        text.Append("source VehicleController.cs 3462-3513\n");
        text.Append("source VehicleController.cs 3515-3549\n");
        text.Append("source VehicleProperties.cs 83-104 111-125 158-184\n");
        text.Append("source VehicleDynamicsState.cs 1-65\n");
        text.Append("source VehicleLimits.cs 80-130\n");
        text.Append("source VehicleParamCodes.cs 112-117\n");
        text.Append("source JoltConfig.cs 63 242 305-308\n");
        text.Append("source JoltPrim.cs 2528-2545\n");
        text.Append("source PhysicsActor.cs 57-62 185 212-216\n");
        text.Append("source ScenePresence.cs 6436\n");
        text.Append("source Harness.cs 38 50-57\n");
        text.Append("source Harness.cs 678-711\n");
        text.Append("source Harness.cs 818-840\n");
        text.Append("source Harness.cs 1106-1118\n");
        text.Append("source Harness.cs 1119-1131\n");
        text.Append("source Harness.cs 1132-1144\n");
        text.Append("source Harness.cs 1624-1625\n");
        text.Append("source Harness.cs 1635-1643\n");
        text.Append("source Harness.cs 1647-1696\n");
        text.Append("source Harness.cs 1840-1946\n");
        text.Append("source ci/runs.txt 34-38\n");
        text.Append("native_file ").Append(native.File).Append('\n');
        text.Append("native_size ").Append(native.Bytes.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("native_sha256 ").Append(native.Sha256).Append('\n');
        text.Append("native_rid ").Append(native.Rid).Append('\n');
        text.Append("native_origin ").Append(native.Origin).Append('\n');

        // The vehicle choice the run's own scene and actor carried, confirmed against
        // the section the harness loaded into that scene.
        text.Append("behaviour ").Append(watch.Behaviour).Append('\n');
        text.Append("presets ").Append(watch.Presets).Append('\n');
        text.Append("vehicle_type ").Append(watch.VehicleType.ToString(CultureInfo.InvariantCulture)).Append('\n');

        // The driver's camera, read back off the live actor through the pin's own
        // `TryGetCameraData` (PhysicsActor.cs 212-216), the call `JoltPrim.DriverCameraAxis`
        // makes to hand the controller a `DriverView` (JoltPrim.cs 2545, assigned at
        // 2533). These are the words the controller was fed, and the noise words are the
        // harness's own settings for them.
        text.Append("driver_in_mouselook ").Append(watch.CameraMouseLook ? "1" : "0").Append('\n');
        text.Append("camera_at ")
            .Append(F(watch.CameraAt.X)).Append(' ').Append(F(watch.CameraAt.Y)).Append(' ')
            .Append(F(watch.CameraAt.Z))
            .Append('\n');
        text.Append("camera_noise_degrees ").Append(F(watch.CameraNoise)).Append('\n');
        text.Append("camera_rate_hz ").Append(watch.CameraRate.ToString("0.###", CultureInfo.InvariantCulture)).Append('\n');
        text.Append("camera_seed ").Append(watch.CameraSeed.ToString(CultureInfo.InvariantCulture)).Append('\n');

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
        text.Append("slope ").Append(F(0f)).Append('\n');
        text.Append("water ").Append(F(water)).Append('\n');
        text.Append("terrain_level ").Append(F(heights[0])).Append('\n');
        text.Append("terrain_rows ").Append(heights.Length.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("terrain_sha256 ").Append(HashBytes(RawBytes(heights))).Append('\n');

        // The box as Setup placed it, read off the actor the run built: `SetupCar`'s
        // `AddBoxOnGround` for the three car runs (Harness.cs 821-826) and
        // `SetupBankingAirplane`'s `AddBox` 60 m up for the bank run (1637). The vehicle's
        // own buoyancy is not among the box's words: on the bank run it is the 1 the
        // scenario overrides it to (1639), and it is recorded on the `vehicle_floats`
        // line below, where the controller answers for it.
        text.Append("box_size ").Append(F(watch.Size.X)).Append(' ').Append(F(watch.Size.Y)).Append(' ').Append(F(watch.Size.Z)).Append('\n');
        text.Append("box_position ").Append(F(watch.Position.X)).Append(' ').Append(F(watch.Position.Y)).Append(' ').Append(F(watch.Position.Z)).Append('\n');
        text.Append("box_rotation ").Append(F(watch.Rotation.X)).Append(' ').Append(F(watch.Rotation.Y)).Append(' ')
            .Append(F(watch.Rotation.Z)).Append(' ').Append(F(watch.Rotation.W)).Append('\n');
        text.Append("box_density ").Append(F(watch.Density)).Append('\n');
        text.Append("box_friction ").Append(F(watch.Friction)).Append('\n');
        text.Append("box_restitution ").Append(F(watch.Restitution)).Append('\n');
        text.Append("box_gravity_modifier ").Append(F(watch.GravityModifier)).Append('\n');
        text.Append("box_buoyancy ").Append(F(watch.Buoyancy)).Append('\n');

        // The exact corrective commands: the effective parameter set the controller
        // holds when the run starts - the preset the shipped section effective-selects
        // for the scenario's vehicle type, under the InWorldz behaviour - as the
        // controller itself answers, not as the scenario's calls would be re-derived.
        text.Append("vehicle_floats ");
        text.Append(string.Join(' ', MouselookFloats.Select(pair =>
            pair.Name + "=" + F(watch.Float(pair.Key)))));
        text.Append('\n');
        text.Append("vehicle_vecs ");
        text.Append(string.Join(' ', MouselookVecs.Select(pair =>
        {
            Vector3 v = watch.Vector(pair.Key);
            return pair.Name + "=" + F(v.X) + "-" + F(v.Y) + "-" + F(v.Z);
        })));
        text.Append('\n');
        text.Append("vehicle_flags ").Append(watch.Flags.ToString("X8", CultureInfo.InvariantCulture)).Append('\n');

        // The motors the scenario holds (Harness.cs 1116, 1129 and 1142), read off the
        // run's own controller at the second heartbeat, after the scenario's first press
        // has landed and been stepped, and the angular motor direction the camera's share
        // left on the motor there. The last is the law's answer to the camera
        // (`AngularMotorDirectionInEffect`, VehicleController.cs 1601): zero on the hold
        // run, where the share is inside the dead zone and the law sets no turn, and the
        // share times the script's direction on the turn and bank runs. `Confirm` refuses
        // a recording whose read never happened, and the replay feeds the same words.
        Vector3 motor = watch.LinearMotor;
        Vector3 angularMotor = watch.AngularMotor;
        text.Append("motor ")
            .Append(F(motor.X)).Append(' ').Append(F(motor.Y)).Append(' ').Append(F(motor.Z))
            .Append('\n');
        text.Append("angular_motor ")
            .Append(F(angularMotor.X)).Append(' ').Append(F(angularMotor.Y)).Append(' ').Append(F(angularMotor.Z))
            .Append('\n');
        text.Append("angular_motor_held ")
            .Append(watch.AngularMotorHeld ? "1" : "0")
            .Append('\n');
        text.Append("angular_motor_in_effect ")
            .Append(F(watch.MotorInEffect.X)).Append(' ').Append(F(watch.MotorInEffect.Y)).Append(' ')
            .Append(F(watch.MotorInEffect.Z))
            .Append('\n');

        // The schedule HoldMotor derives for the motor, which it sends at every key
        // repeat and zeroes once at the hold (Harness.cs 678-697): NextKey starts at 0,
        // the key is re-sent at the first heartbeat whose Now is at or past NextKey and
        // then NextKey advances by KeyRepeat, and the first heartbeat whose Now is at or
        // past Hold zeroes it once. The replay feeds the same heartbeats.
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
        // Only the turn channel releases inside its window: the pin's CI hold of 16 s
        // over a 20 s run. The other three hold their motor for the scenario's own 1000 s,
        // longer than the 25 s and 15 s windows (Harness.cs 1123 and 1136), so a run that
        // never released records -1 and says so rather than refusing the run the scenario
        // asks for. The turn channel would be lying about its inputs if it had not.
        if (channel == MouselookChannel.Turn && !released)
            throw new InvalidOperationException(
                name + " never released its motor inside its "
                + duration.ToString("R", CultureInfo.InvariantCulture) + " s run");
        text.Append("motor_heartbeats ")
            .Append(string.Join(' ', sent.Select(k => k.ToString(CultureInfo.InvariantCulture)))).Append('\n');
        text.Append("motor_release_heartbeat ").Append(releaseBeat.ToString(CultureInfo.InvariantCulture)).Append('\n');

        Summary summary = result.Summary;
        // The car runs carry a stop rule of their own (`SetupCar` sets `StopAtRest`,
        // Harness.cs 839) and the bank run does not, but all four carry every heartbeat
        // of their window: a run that stopped early would not be the row's window and is
        // refused here rather than recorded.
        if (result.Samples.Count != frames)
            throw new InvalidOperationException(
                name + " ran " + result.Samples.Count.ToString(CultureInfo.InvariantCulture)
                + " samples, not the scenario's " + frames.ToString(CultureInfo.InvariantCulture) + " heartbeats");
        // The release relation, per channel, against the run's own `ReleaseAt` - which
        // `SetupCar` sets to `NextKey + Hold` (Harness.cs 837-838) on the three car runs
        // and `SetupBankingAirplane` leaves NaN (1635-1643) - and against the summary the
        // pin's own measurement derives from it (`Summarise`, 2104-2132: `ReleaseT` is the
        // run's `ReleaseAt` wherever a release exists and NaN where it does not). A run
        // that measured a release elsewhere would make this recording lie about its
        // inputs. On the turn run these are the pin's committed baseline's own figures.
        if (channel == MouselookChannel.Bank)
        {
            if (!double.IsNaN(watch.ReleaseAt) || !double.IsNaN(summary.ReleaseT))
                throw new InvalidOperationException(
                    name + " measured a release (" + watch.ReleaseAt.ToString("R", CultureInfo.InvariantCulture)
                    + " s, summary " + summary.ReleaseT.ToString("R", CultureInfo.InvariantCulture)
                    + "); SetupBankingAirplane sets no ReleaseAt, so the scenario holds its motor for its whole run");
        }
        else if (Math.Abs(watch.ReleaseAt - hold) > 1e-9 || Math.Abs(summary.ReleaseT - hold) > 1e-9)
        {
            throw new InvalidOperationException(
                name + " released at " + watch.ReleaseAt.ToString("R", CultureInfo.InvariantCulture)
                + " s (summary " + summary.ReleaseT.ToString("R", CultureInfo.InvariantCulture)
                + "), not at this channel's hold " + hold.ToString("R", CultureInfo.InvariantCulture));
        }
        text.Append("sample_count ").Append(result.Samples.Count.ToString(CultureInfo.InvariantCulture)).Append('\n');
        text.Append("frames ").Append(frames.ToString(CultureInfo.InvariantCulture)).Append('\n');
        AppendSummary(text, summary);
        // The run's own tilt and height figures, on the carturn recording's line names
        // so one reader serves both: the summary's max tilt over the run, the peak centre
        // height, and when the run left the region (NaN when it never did; the summary
        // sets it after Summarise, Harness.cs 1949).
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
            text.Append(" tilt=").Append(F(sample.Tilt));
            text.Append(" touching=").Append(sample.Touching ? "1" : "0");
            text.Append(" awake_bodies=").Append(sample.Active.ToString(CultureInfo.InvariantCulture));
            text.Append(" height=").Append(F(sample.Height));
            text.Append('\n');
        }
        return text.ToString().Replace("\r\n", "\n");
    }

    /// <summary>The mouselook runs' own words, read off the scene, the actor and the
    /// controller the scenario's `Setup` left, and the checks that tie them to the
    /// shipped [Jolt] section the harness loaded into that scene, to the channel's camera
    /// and mouselook state, and to the mode the row requires. The reads mirror
    /// `AirplaneWatch.Read`; this watch adds the camera words the pin's own
    /// `TryGetCameraData` answers and the angular motor direction the camera's share
    /// left.</summary>
    sealed class MouselookWatch
    {
        private readonly MouselookChannel _channel;
        private readonly string _name;

        public MouselookWatch(MouselookChannel channel, string name)
        {
            _channel = channel;
            _name = name;
        }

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

        /// <summary>The camera the run fed, read back through the actor's own
        /// `TryGetCameraData`, and the mouselook state that came with it.</summary>
        public Vector3 CameraAt;
        public bool CameraMouseLook;
        public bool CameraRead;

        /// <summary>The harness's camera-noise settings, as the run took them: 0 on every
        /// channel, which `Confirm` holds.</summary>
        public float CameraNoise;
        public double CameraRate;
        public int CameraSeed;

        /// <summary>The effective parameter set, as the controller answers it.</summary>
        public readonly Dictionary<VehFloatParam, float> FloatValues = new();
        public readonly Dictionary<VehVectorParam, Vector3> VecValues = new();
        public int Flags;

        /// <summary>Whether the run held an angular motor, and the two motor vectors the
        /// controller holds, read at the second heartbeat.</summary>
        public bool AngularMotorHeld;
        public Vector3 LinearMotor;
        public Vector3 AngularMotor;

        /// <summary>The angular motor direction the motor works on at that heartbeat -
        /// `AngularMotorDirectionInEffect` (VehicleController.cs 1601), the camera's
        /// share where the law set it and the script's direction elsewhere.</summary>
        public Vector3 MotorInEffect;
        public bool MotorRead;

        /// <summary>The run's controller, kept from `Read` so the heartbeat read reaches
        /// its internal members without reflecting the actor again.</summary>
        public VehicleController Controller;

        private int _heartbeats;

        /// <summary>Reads the run while it is live, after the scenario's `Setup` has
        /// placed its box, its vehicle and its camera. The camera is read through the
        /// actor's own `TryGetCameraData` (PhysicsActor.cs 212-216), the call
        /// `JoltPrim.DriverCameraAxis` makes to hand the controller a `DriverView`
        /// (JoltPrim.cs 2533 and 2543-2545), so the words are the ones the controller was
        /// fed and not the ones the scenario's call transcribes. The call has no side
        /// effect of its own - it invokes the subscribed delegate and returns what it
        /// answers - and `Confirm` holds the harness's camera noise at 0, where the
        /// delegate is a closure over a fixed `CameraData` (Harness.cs 1689-1695).</summary>
        public void Read(Run run)
        {
            if (run.PhysicsScene is not JoltScene scene)
                throw new InvalidOperationException(_name + "'s scene was not Jolt");
            object settings = Member(scene, "VehicleSettings");
            Behaviour = ((VehicleBehaviour)Member(settings, "Behaviour")).ToString();
            Presets = ((VehiclePresetSet)Member(settings, "Presets")).ToString();
            CollisionSteps = (int)Member(scene, "CollisionSteps");
            PhysicsActor actor = run.Actor;
            if (actor == null)
                throw new InvalidOperationException(_name + " placed no actor");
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
            HarnessOptions o = run.Options;
            CameraNoise = o.CameraNoiseDegrees;
            CameraRate = o.CameraRateHz;
            CameraSeed = o.CameraSeed;

            CameraData camera = actor.TryGetCameraData();
            if (camera == null)
                throw new InvalidOperationException(
                    _name + "'s actor answered no camera data, so the run fed the controller none");
            CameraAt = camera.CameraAtAxis;
            CameraMouseLook = camera.MouseLook;
            CameraRead = true;

            VehicleController controller = (VehicleController)Member(actor, "_vehicle");
            if (controller == null)
                throw new InvalidOperationException(_name + "'s actor carries no vehicle controller");
            Controller = controller;
            foreach ((string _, VehFloatParam key) in MouselookFloats)
                FloatValues[key] = controller.GetFloatParam(key);
            foreach ((string _, VehVectorParam key) in MouselookVecs)
                VecValues[key] = controller.GetVecParam(key);
            object props = Member(controller, "_props");
            Flags = (int)(ExtendedVehicleFlags)Member(props, "Flags");
        }

        /// <summary>Reads the run's motors at the second heartbeat - the first has not
        /// stepped yet, and on the turn run the release is sixteen seconds away: whether
        /// an angular motor is held, the two vectors the controller holds, and the
        /// angular motor direction the motor works on, which is where the camera's share
        /// lands.</summary>
        public void ReadMotor(Run run)
        {
            int index = _heartbeats++;
            if (index != 1)
                return;
            if (Controller == null)
                throw new InvalidOperationException("heartbeat 1 has no controller to read");
            AngularMotorHeld = (bool)Member(Controller, "AngularMotorSet");
            LinearMotor = Controller.GetVecParam(VehVectorParam.LinearMotorDirection);
            AngularMotor = Controller.GetVecParam(VehVectorParam.AngularMotorDirection);
            MotorInEffect = (Vector3)Member(Controller, "AngularMotorDirectionInEffect");
            MotorRead = true;
        }

        /// <summary>Refuses to record when the run's words are not the stock mode the
        /// row requires, not what the shipped section sets for itself, not the run this
        /// channel asks for, or not a camera and a motor the law can read. Every
        /// expectation below is the pin's own enum member, the pin's own compiled default
        /// or the section's own key, never a transcribed word.</summary>
        public void Confirm(IConfig shipped)
        {
            // The mode the row requires: the stock InWorldz behaviour and, under it with
            // `VehiclePresets` unset, the legacy preset values (JoltConfig.cs 305-308).
            Require(Behaviour, VehicleBehaviour.InWorldz.ToString(), "the run's vehicle behaviour");
            Require(Presets, VehiclePresetSet.Legacy.ToString(), "the run's effective presets");
            // The type code is the enum member the scenario's own `MakeVehicle` call
            // names: the car for the three car runs (Harness.cs 1113 and 1126, through
            // `SetupCar` at 827) and the airplane for the bank run (1139, through
            // `SetupBankingAirplane` at 1638).
            int want = _channel == MouselookChannel.Bank
                ? (int)HarnessVehicle.TYPE_AIRPLANE
                : (int)HarnessVehicle.TYPE_CAR;
            if (VehicleType != want)
                throw new InvalidOperationException(
                    _name + "'s actor carries vehicle type " + VehicleType.ToString(CultureInfo.InvariantCulture)
                    + "; the scenario makes " + want);
            // The section's own spellings, where it sets one: `VehiclePresets` overrides
            // the behaviour's set where the section sets it (JoltConfig.cs 306), so a
            // section that set it to Documented has to be seen here rather than read off
            // the run's word alone.
            Same(shipped, "VehicleBehaviour", Behaviour);
            Same(shipped, "VehiclePresets", Presets);
            // The solver's steps at the rate the run took. `PhysicsStepRate` is 0, so the
            // scene solves with the section's own `CollisionSteps` (JoltConfig.cs
            // 409-412).
            string steps = shipped.Get("CollisionSteps");
            if (steps == null
                || !int.TryParse(steps.Trim(), NumberStyles.Integer, CultureInfo.InvariantCulture, out int wanted)
                || wanted != CollisionSteps)
            {
                throw new InvalidOperationException(
                    "the shipped [Jolt] section sets CollisionSteps " + (steps ?? "nothing")
                    + " and the run solved with " + CollisionSteps.ToString(CultureInfo.InvariantCulture));
            }
            // The camera this channel feeds, and the mouselook state that came with it.
            // `HarnessOptions.DriverInMouselook` is what the harness's `DriverCamera`
            // puts in the CameraData it subscribes (Harness.cs 1684 and 1693), and the
            // read back through the actor's own `TryGetCameraData` is the word the
            // controller's gate tests (VehicleController.cs 3495-3496).
            bool wantMouselook = _channel != MouselookChannel.HoldOut;
            if (!CameraRead)
                throw new InvalidOperationException(_name + "'s camera was never read off a live run");
            if (CameraMouseLook != wantMouselook)
                throw new InvalidOperationException(
                    _name + " fed the controller MouseLook " + (CameraMouseLook ? "true" : "false")
                    + "; the channel asks for " + (wantMouselook ? "true" : "false"));
            if (!float.IsFinite(CameraAt.X) || !float.IsFinite(CameraAt.Y) || !float.IsFinite(CameraAt.Z)
                || CameraAt.X * CameraAt.X + CameraAt.Y * CameraAt.Y + CameraAt.Z * CameraAt.Z < 1e-6f)
                throw new InvalidOperationException(
                    _name + "'s camera has no direction: " + CameraAt
                    + "; the controller refuses one at VehicleController.cs 3490-3493");
            // The harness's shaking camera is not reproducible from a fixture: it is
            // seeded (Harness.cs 1655) and re-drawn at every camera update (1672-1678),
            // and the pin's own CI uses it to measure whether the steering hunts rather
            // than to record a law. This row's transition and release are the mouselook
            // state and the motor's release, so no channel here shakes the camera.
            if (CameraNoise != 0f)
                throw new InvalidOperationException(
                    _name + "'s run shook its camera by " + CameraNoise.ToString("R", CultureInfo.InvariantCulture)
                    + " degrees; a seeded camera is not reproducible from a fixture");
            // The flag the channel's scenario sets, read off the run's own flag word:
            // MOUSELOOK_STEER 0x80 for the three car runs, MOUSELOOK_BANK 0x100 for the
            // bank one (Harness.cs 1624-1625, the harness's own constants for the two
            // flags, set through `SetupCar` at 835 and `SetupBankingAirplane` at
            // 1640-1641).
            int flag = _channel == MouselookChannel.Bank ? Harness.MouselookBankFlag : Harness.MouselookSteerFlag;
            if ((Flags & flag) == 0)
                throw new InvalidOperationException(
                    _name + "'s run carries the flag word " + Flags.ToString("X8", CultureInfo.InvariantCulture)
                    + " without " + flag.ToString("X8", CultureInfo.InvariantCulture));
            // The two mouselook ranges the dead zone is measured against, and the clamp a
            // script's own set of either goes through (VehicleController.cs 562-567, to
            // [`VehicleLimits.ThresholdMouselookAngle`, pi]). A range outside the clamp is
            // not the run this channel describes.
            foreach (VehFloatParam key in new[] { VehFloatParam.MouselookAzimuth, VehFloatParam.MouselookAltitude })
            {
                float range = FloatValues[key];
                if (!(range >= VehicleLimits.ThresholdMouselookAngle && range <= (float)Math.PI))
                    throw new InvalidOperationException(
                        _name + "'s " + key + " is " + range.ToString("R", CultureInfo.InvariantCulture)
                        + ", outside the clamp VehicleController.cs 562-567 holds a script's set to");
            }
            // The bank run's hold-up: `SetupBankingAirplane` overrides the buoyancy to 1
            // so the airplane's turn is the banking's and not a fall (Harness.cs 1639).
            // The three car runs carry their preset's own and are not held to a value.
            if (_channel == MouselookChannel.Bank && FloatValues[VehFloatParam.Buoyancy] != 1f)
                throw new InvalidOperationException(
                    _name + "'s vehicle buoyancy is "
                    + FloatValues[VehFloatParam.Buoyancy].ToString("R", CultureInfo.InvariantCulture)
                    + "; SetupBankingAirplane holds the airplane up with 1 (Harness.cs 1639)");
            // The motor words and the motor direction the recording carries are read off
            // the run's controller at the second heartbeat. A recording whose read never
            // happened would be writing literals again, and a non-finite one would hand
            // the replay an input the pin never held.
            if (!MotorRead)
                throw new InvalidOperationException(
                    _name + "'s motors were never read at heartbeat 1, so its motor words are not the pin's");
            if (!float.IsFinite(LinearMotor.X) || !float.IsFinite(LinearMotor.Y)
                || !float.IsFinite(LinearMotor.Z) || !float.IsFinite(AngularMotor.X)
                || !float.IsFinite(AngularMotor.Y) || !float.IsFinite(AngularMotor.Z)
                || !float.IsFinite(MotorInEffect.X) || !float.IsFinite(MotorInEffect.Y)
                || !float.IsFinite(MotorInEffect.Z))
                throw new InvalidOperationException(
                    _name + "'s motor vectors are not finite: " + LinearMotor + ", " + AngularMotor
                    + " and " + MotorInEffect);
        }

        public float Float(VehFloatParam key) => FloatValues[key];
        public Vector3 Vector(VehVectorParam key) => VecValues[key];

        static void Require(string got, string want, string what)
        {
            if (!string.Equals(got, want, StringComparison.Ordinal))
                throw new InvalidOperationException(
                    what + " is " + got + "; the row's mouselook channel requires " + want);
        }

        /// <summary>A key the section leaves out takes the module's compiled default,
        /// which the run's own word already says; one it sets must spell what the run
        /// ended up with.</summary>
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